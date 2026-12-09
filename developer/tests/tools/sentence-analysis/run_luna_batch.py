"""Run resumable per-article analysis using Codex gpt-6-luna medium."""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
from threading import Event
from uuid import uuid4

from import_analyses import Rejected, encode, import_analyses, validate

PROMPT = """你是英语句法分析器，为雅思考生生成语义结构树。输入为同一文章的 JSONL，
每行有 sentenceId、text、prev。仅输出逐句 JSONL，保留句子 ID，不调用工具、不加围栏。
输出字段 sentenceId、skip:false、skeleton（英文主干，仅主谓宾或表语）、
gist（60字以内中文意译）、nodes。确非完整句子只返回 sentenceId、skip:true。
节点字段为 id、parent（顶层 null，其余为父节点ID）、role、form、tags、text、zh、rel。
text 逐字连续复制原句；子片段落在父片段内；同级按原文顺序且不重叠。
4–25节点，最多4层。短句也至少拆4个有意义的节点。不必覆盖每个词。
role 必须为 subject predicate object complement attribute adverbial appositive parenthetical
conjunction main_clause head。main_clause 仅用于 and/but/分号连接的并列分句。
form 必须为 word phrase prep_phrase nonfinite relative_clause noun_clause adverbial_clause
clause coordination。tags 允许为空，选自 modal phrasal_verb passive inversion ellipsis
comparison emphasis there_be it_formal negation。
zh 不超过20个汉字，代词写出指代，省略补全；rel 是2–8个汉字的关系，可带英文修饰目标。
如有 repairReason 和 previousOutput，按给出的错误修复上一轮输出并重新输出完整 JSON 对象。
定语从句的 role 为 attribute，状语从句的 role 为 adverbial，relative_clause 与
adverbial_clause 只可作为 form。输出紧凑 JSONL，relation 尽量用短中文，例如“从句主语”。
主干较简单时，使用 4–7 个对理解有帮助的节点；长句优先标注主干和关键从句，
避免仅为覆盖词汇而增加嵌套。完整的直接引语、引号损坏或缺少结尾标点也须分析。
"""


def rows(path):
    if not path.exists():
        return []
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def write(path, records):
    stage = path.with_suffix(path.suffix + ".tmp")
    stage.write_text("".join(encode(row) + "\n" for row in records), encoding="utf-8", newline="\n")
    stage.replace(path)


def model(binary, request, scratch, log):
    result = scratch / f"{log.stem}.response"
    repair = ""
    if all("repairReason" in row for row in request):
        repair = (
            "\n本轮都是拒收句。按原句从左到右重新核对每个节点。"
            "上一轮结果只供定位错误，允许重新划分片段。"
            "修复优先输出 4–8 个节点，尽量只用两层，保留主干及关键从句。"
            "从句的父节点必须包含该从句的完整原文；不能包含时，调整父片段，"
            "或省去该层非必要拆分。不要迫使两个成分的片段重叠。"
            "角色与形式分开：主语为 subject，谓语为 predicate，"
            "定语从句用 attribute / relative_clause，状语从句用 adverbial / adverbial_clause。"
        )
    prompt = PROMPT + repair + "\n" + "\n".join(map(encode, request))
    with log.open("w", encoding="utf-8") as trace:
        proc = subprocess.run(
            [binary, "exec", "-m", "gpt-6-luna", "-c", 'model_reasoning_effort="medium"',
             "--ephemeral", "--skip-git-repo-check", "-s", "read-only", "-C", str(scratch),
             "-o", str(result), "-"],
            input=prompt, encoding="utf-8", stdout=trace, stderr=subprocess.STDOUT, timeout=600,
        )
    if proc.returncode or not result.exists():
        tail = log.read_text(encoding="utf-8", errors="replace").splitlines()[-15:]
        detail = next((line for line in reversed(tail) if "error" in line.lower()), "")
        raise RuntimeError(f"Codex failed (exit {proc.returncode}); {detail[:300]}; see {log}")
    log.with_suffix(".response.jsonl").write_bytes(result.read_bytes())
    yield from response_rows(result)


def response_rows(path):
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(record, dict):
            yield record


def capture(record, by_id, accepted, rejected):
    sid = record.get("sentenceId")
    if not isinstance(sid, str) or sid not in by_id or sid in accepted:
        return
    try:
        if record.get("skip") is not True:
            if record.get("skip") is not False:
                raise Rejected("skip must be false for a complete sentence")
            validate(record, by_id[sid]["text"])
        accepted[sid] = record
        rejected.pop(sid, None)
    except Rejected as error:
        reason = str(error)
        if error.node_id:
            reason = f"{reason} (node {error.node_id})"
        rejected[sid] = {"reason": reason, "previousOutput": record}


def process_exam(source, result, work, output, binary, stop, chunk_size):
    if stop.is_set():
        return None
    inputs = rows(source)
    by_id = {row["sentenceId"]: row for row in inputs}
    work.mkdir(parents=True, exist_ok=True)
    checkpoint = work / "checkpoint.jsonl"
    issues = work / "rejects.jsonl"
    accepted = {}
    rejected = {row["sentenceId"]: row for row in rows(issues)}
    for record in rows(result) + rows(checkpoint):
        capture(record, by_id, accepted, rejected)
    for path in sorted(work.glob("*.response.jsonl"), key=lambda path: path.stat().st_mtime):
        for record in response_rows(path):
            capture(record, by_id, accepted, rejected)
    run_id = uuid4().hex[:8]
    with tempfile.TemporaryDirectory(prefix="ielts-luna-") as directory:
        scratch = Path(directory)
        for attempt, batch_size in enumerate((chunk_size, min(chunk_size, 6), min(chunk_size, 2), 1)):
            outstanding = [sid for sid in by_id if sid not in accepted]
            for start in range(0, len(outstanding), batch_size):
                if stop.is_set():
                    return None
                ids = outstanding[start:start + batch_size]
                batch = {sid: by_id[sid] for sid in ids}
                request = []
                for sid in ids:
                    item = {key: by_id[sid][key] for key in ("sentenceId", "text", "prev")}
                    if issue := rejected.get(sid):
                        item["repairReason"] = issue["reason"]
                        if "previousOutput" in issue:
                            item["previousOutput"] = issue["previousOutput"]
                    request.append(item)
                try:
                    for record in model(binary, request, scratch, work / f"{run_id}-{attempt}-{start}.log"):
                        capture(record, batch, accepted, rejected)
                except subprocess.TimeoutExpired:
                    for sid in ids:
                        rejected.setdefault(sid, {"reason": "model response timed out"})
                except (RuntimeError, OSError, subprocess.SubprocessError):
                    stop.set()
                    raise
                for sid in ids:
                    if sid not in accepted:
                        rejected.setdefault(sid, {"reason": "missing or invalid JSON row"})
                write(checkpoint, accepted.values())
                write(issues, (
                    {"sentenceId": sid, **issue} for sid, issue in rejected.items()
                ))
    if len(accepted) != len(inputs):
        raise RuntimeError(f"{len(inputs) - len(accepted)} unresolved sentences; see {work}")
    write(result, (accepted[sid] for sid in by_id))
    stats, reasons = import_analyses(source, result, output, work / "pack-rejects.jsonl")
    return {"examId": source.stem, **stats, "reasons": reasons}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("inputs", type=Path)
    cli.add_argument("answers", type=Path)
    cli.add_argument("work", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--workers", type=int, default=3)
    cli.add_argument("--chunk-size", type=int, choices=range(1, 13), default=12, metavar="1–12")
    cli.add_argument("--exclude", nargs="*", default=[])
    args = cli.parse_args()
    binary = shutil.which("codex.cmd") or shutil.which("codex")
    if not binary:
        cli.error("Codex CLI is unavailable")
    for directory in (args.answers, args.work, args.output):
        directory.mkdir(parents=True, exist_ok=True)
    inputs = sorted(path for path in args.inputs.glob("*.jsonl") if path.stem not in args.exclude)
    if not inputs:
        cli.error("No sentence inputs")
    failures = 0
    stop = Event()
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        futures = {
            pool.submit(process_exam, source, args.answers / source.name, args.work / source.stem,
                        args.output, binary, stop, args.chunk_size): source for source in inputs
        }
        for future in as_completed(futures):
            try:
                if result := future.result():
                    print(encode(result), flush=True)
            except (RuntimeError, OSError, ValueError, subprocess.SubprocessError) as error:
                print(encode({"examId": futures[future].stem, "error": str(error)}), flush=True)
                failures += 1
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
