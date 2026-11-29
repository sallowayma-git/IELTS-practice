"""Apply the reviewed 2026-11-28 paragraph repairs to the 32 synced sources.

Source tree is read-only. Recipes refer to nonempty source <p> elements, excluding
exam instructions and the publisher footer (the P numbers in the review packets).
Run from the repository root. A source hash guard prevents replay against new text.
"""
import hashlib
import html
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
SOURCE = Path('F:/workspace/IELTS Atlas/assets/generated')
FIXTURES = Path(__file__).resolve().parent / 'fixtures' / 'source-sync-20261128'
RECIPES = {}


def load(path):
    text = path.read_text(encoding='utf-8')
    start = re.search(r'\.register\([^,]+,\s*', text).end()
    data, length = json.JSONDecoder().raw_decode(text[start:])
    return text[:start], data, text[start + length:]


def plain(value):
    return ' '.join(html.unescape(re.sub(r'<[^>]*>', '', value)).split())


def split(value, *starts):
    offsets = [0]
    for marker in starts:
        assert value.count(marker) == 1, marker
        offsets.append(value.index(marker))
    assert offsets == sorted(offsets)
    offsets.append(len(value))
    return [value[a:b].strip() for a, b in zip(offsets, offsets[1:])]


def notes(exam_id):
    return [n['text'] for n in load(SOURCE / 'reading-explanations' / f'{exam_id}.js')[1]['passageNotes']]


def put(exam_id, paragraphs, *, headings=None, subtitles=(), footnotes=(), credits=()):
    RECIPES[exam_id] = dict(paragraphs=paragraphs, headings=headings or {},
                           subtitles=subtitles, footnotes=footnotes, credits=credits)


# Preserve usable translations, splitting at reviewed semantic boundaries.
t = notes('p1-high-171')
put('p1-high-171', t)
t = notes('p1-high-200')
a = split(t[0], '近年来，RFDS')
b = split(t[1], '偏远地区的人们很少')
c = split(t[2], '虽然城镇中心的牙医')
d = split(t[3], '由于偏远地区的牙科服务不多')
e = split(t[4], '向供水添加氟化物', '尽管面临许多挑战')
put('p1-high-200', [a[0], a[1] + b[0], b[1], *c, *d, e[0], e[1],
    e[2] + '它在偏远社区的服务显著改善了牙齿健康，并支持重要的口腔卫生和健康行动。'])
t = notes('p1-high-211')
a = split(t[0], '十月的一个下午', '托宾走到', '托宾重新放置')
b = split(t[1], '惠灵顿的法医')
c = split(t[2], '当然，这个年龄')
d = split(t[3], '两个世纪后')
put('p1-high-211', [*a, b[0].replace('生前记忆之前', '早于现存人们所能记得的年代'), b[1] + c[0], c[1], *d], subtitles=(1,))
t = notes('p1-high-216')
a = split(t[3], '在引入澳大利亚之前')
b = split(t[4], '甘蔗蟾蜍体型大')
put('p1-high-216', ['一种被引入澳大利亚用于控制害虫的蟾蜍，如何自身成为害物。',
    *t[:3], a[0], (a[1] + b[0]).replace('像兔子一样大的害虫', '像兔灾一样严重的祸害'), b[1].replace('但对本土野生动物危害显著：',
    '直到最近，人们仍不了解这种毒液的毒性，但如今已经清楚它对本土野生动物危害显著：'), t[5]], subtitles=(1,))
t = notes('p1-high-227')
put('p1-high-227', ['美国一场非同寻常的法庭风波。', *t[:4],
    *split(t[4], '桑普森案件的核心'), *t[5:]], subtitles=(1,))
t = notes('p1-low-138')
put('p1-low-138', [t[0].replace('，其作品成为澳大利亚艺术的重要代表', ''), *t[1:7], *split(t[7], '1953 年'), t[8]])
t = notes('p1-low-46')
put('p1-low-46', [*split(t[0], '1956 年'), *t[1:]])
t = notes('p1-low-48')
a = split(t[3], '\n_坦布尔')
b = split(t[9], '\n_扇形支撑')
put('p1-low-48', [*t[:3], a[0], *t[4:9], b[0],
    '坦布尔：一种琴身较小、呈梨形的长颈弦乐器。',
    '扇形支撑面板：置于音箱内、形状像扇子的加固结构。'], footnotes=(11, 12))
t = notes('p1-medium-119')
put('p1-medium-119', [*t[:7], *split(t[7], '同时还要面对钢结构'),
    '纸浆：将木材压碎至足够柔软后形成的造纸原料。'], footnotes=(10,))
t = notes('p2-high-201')
put('p2-high-201', [t[0].replace('两项以上的复杂任务', '两项或更多复杂任务'),
    *split(t[1], '以经典的多任务场景'), *t[2:]])
t = notes('p2-medium-213')
put('p2-medium-213', ['卫星技术正在帮助农民提高作物产量。', *t,
    '叶绿素：植物中吸收太阳光的绿色物质。'], subtitles=(1,), footnotes=(9,))
t = notes('p3-high-173')
put('p3-high-173', ['他是一些最著名英语故事的作者，作品包括《金银岛》和《化身博士》。', t[0], *split(t[1], '二是冒险故事'), *t[2:]], subtitles=(1,))
RECIPES['p3-high-173']['paragraphs'][2] = RECIPES['p3-high-173']['paragraphs'][2].rstrip('；') + '。'
RECIPES['p3-high-173']['paragraphs'][3] = RECIPES['p3-high-173']['paragraphs'][3].replace('二是冒险故事', '此外，冒险故事').replace(
    '；三是', '。想到约瑟夫·康拉德和格雷厄姆·格林这样的作家，就能看出这种偏见的荒谬，但不能假装它并不存在于我们的高雅文化之中；三是')
t = notes('p3-low-166')
put('p3-low-166', ['地球化改造听起来或许像科幻小说，但有人相信，可以把这种幻想变为事实。', *t], subtitles=(1,))
t = notes('p3-medium-154')
put('p3-medium-154', [*t[:6], *split(t[6], '这一激进结论'), *t[7:]])
t = notes('p3-low-55')
put('p3-low-55', [line for value in t for line in value.splitlines()[1:]], headings={
    'Packaging': '包装', 'Design considerations': '设计考量',
    'Safety and compliance': '安全与合规', 'Design principles and guidelines': '设计原则与指南',
    'Innovation': '创新'})
t = notes('p2-high-09')[0].splitlines()
put('p2-high-09', [t[i] for i in [1, 3, 4, 6, 7, 8, 10, 11, 13, 14]], headings={
    'A review of the classical and neoclassical theories of organisational structures': t[0],
    'The Classical Approach': t[2], 'Criticism of the Classical Approach': t[5],
    'The Neoclassical Approach': t[9], 'Criticisms of the Neoclassical Approach': t[12]})
t = notes('p3-high-189')
paragraphs = [line for value in t for line in value.splitlines()
              if line.strip() and not line.startswith('Paragraph ')]
paragraphs = [line.replace('头头蜥', '楔齿蜥').replace('大英博物，', '大英博物馆，')
    .replace('八哥（starlings）和椋鸟（mynahs）', '椋鸟（starlings）和八哥（mynahs）')
    .replace('这是 1800 年以来首次出现增长', '这是1800年来首次扭转数量下降的趋势') for line in paragraphs]
put('p3-high-189', paragraphs)
t = notes('p1-low-116')[0].splitlines()
t = [re.sub(r'^核心段落[^：]+：', '', line) for line in t]
a = split(t[0], '英国威尔士班戈大学')
t[-1] = t[-1].replace('网页弹窗广告', '闪动的网页横幅广告')
put('p1-low-116', [a[1], *t[1:5], *split(t[5], '这与行业 “曝光越多越好”')], headings={
    'The harder advertisers try to get your attention, the more your brain ignores them.': a[0]})
t = notes('p3-high-150')
a = split(t[0], '两项实验中，')
b = split(t[1], '7-38-55 公式源于', '此外，该公式')
c = split(t[2], '梅拉比安本人也强调：', '部分教材作者会注明')
put('p3-high-150', ['一项于1967年开展的非语言沟通研究至今仍被广泛引用。David Lapakko考察了原研究的局限。',
    *a, b[0].rstrip('；') + '。', b[1],
    '我担忧的是，人们对这项研究的解读在教学文献中获得了如此突出的地位。许多用于公共演讲、人际沟通和组织沟通训练的基础教材，都采用了这个7–38–55公式。',
    *c, t[3]], subtitles=(1,))


# Replacements below are translated from the actual source paragraphs. The old
# entries were incomplete summaries or described facts absent from this version.
put('p1-low-40', [
    '原始人开始用双手进行创造时，也开始为生活增添色彩。他们用赭石等天然材料给兽皮染色、装饰贝壳和羽毛，并在洞穴墙壁上作画。赭石是含氧化铁的天然黄褐色土。科学家已经确认，洞穴壁画中由赭石制成的黑、白、黄和红色颜料，可追溯至公元前15000年以前。随着定居点和农业在约公元前7000年至2000年间发展，人们开始生产织物，并用赭石等天然物质给它们染色。',
    '天然染料，即用自然界中的物质制成的染料，可以分为直接染料和媒染染料两类。直接染料不需要其他化学品或添加剂的帮助，就能固着于纤维。媒染染料需要媒染剂，通常是金属盐，用来固色，防止颜色被洗掉或被阳光晒褪。大多数天然染料属于媒染染料，需要在染色过程的某个阶段将媒染剂溶液施用于纤维。',
    '历史上，人们用羊毛、丝和棉三种天然纤维制作织物。欧洲发现过可追溯至公元前2000年的羊毛织物遗存。羊毛是中世纪常见的衣料，既有染色的，也有保持本色的，由专业作坊和家庭加工。丝绸从中国输入欧洲，14至16世纪，法国、西班牙和意大利建立了主要的丝绸生产中心。由于大多数丝绸需要染色，而且要求使用最优质的染料，这些中心也成为染色技术中心。棉布在欧洲被视为奢侈品，因为它远从印度进口，并在装船前染好颜色。棉布也因染色鲜艳、不易褪色而受到重视。',
    '能使织物色彩鲜亮，又能经受洗涤和日晒而不褪色的染料非常珍贵。其中一些曾被珍视和交易的颜色名称，今天仍为人们熟知。例如，泰尔紫起源于2000年前的地中海地区，胭脂虫红则是一种来自拉丁美洲的红色染料。两者均来自动物：某些贝类的黏液能产生浓郁的泰尔紫，胭脂虫红则从昆虫中提取。另外两种天然色源是藏红花和靛蓝。黄色染料的原料藏红花来自某种番红花的花朵，这种植物被认为最早栽培于地中海东部的克里特岛。原产印度的一种植物的叶子被用来制作靛蓝，它曾是蓝色的主要来源。',
    '几个世纪以来，随着社会发展，对染料和染色织物的需求不断增加。到17世纪，全球航运和贸易网络已经建立，世界各地的染料得以运往欧洲。人们可以混合多种染料，为富人和权贵制作丰富的颜色。下层民众给纤维染色的选择则有限。他们无钱购买异国进口染料，乡村服装因而多为黑色、棕色、灰色和黄褐色。不过，乡民也有一些获得更多颜色的资源。他们一直把当地植物用作食物，许多植物也用作药物，有时还能用作染料。家庭染匠会利用任何能染出好颜色的植物。采黑莓做果酱的人很快发现这种野果也能制作蓝色染料。制作蜂蜜酒前清洗蜂箱所得的液体可用作黄色染料。欧洲许多地区生长的苔藓则被用来制作绿色染料。',
    '19世纪中叶，人们对化学的兴趣大增，染色技术也出现了几项重要创新。欧洲著名科学家威廉·冯·霍夫曼的学生W. H. 珀金，意外发现了第一种合成染料，后来称为苯胺紫。这种颜色大受欢迎，使珀金得以开设自己的工厂，并继续开发更多颜色的合成染料。欧洲的合成染料生产不断增长，到该世纪末，几乎每年都有新的合成染料取得专利。',
    '最终，传统天然染料不再受欢迎，被新型合成染料取代。如今，只有少数偏远地区仍在商业规模上使用天然染料；这些地区的人们要么难以获得合成染料，要么有意保留古老的染色习俗。'])
put('p1-low-47', [
    '有些发现十分奇特，需要几十年甚至几个世纪才能充分理解其意义。伯吉斯页岩化石层就是其中之一，它记录了生活在5.05亿年前的奇异生物。这个化石层一个多世纪前发现于加拿大落基山脉，1989年，美国古生物学家斯蒂芬·杰伊·古尔德的《奇妙的生命》一书使它广为人知。',
    '伯吉斯页岩化石形成时，后来成为加拿大的陆块位于地球赤道附近。整个海洋生态系统被泥土掩埋，泥土最终硬化，数亿年后在落基山脉的岩石露头中显现出来，生物因而得以保存。19世纪末，加拿大铁路工人在山中挖掘时报告了惊人的化石发现。美国古生物学家查尔斯·沃尔科特据此前往考察，据说他于1909年被一块页岩绊倒，从而发现了当地丰富的标本。因为化石记录突然中断，人们长期认为，这些奇特动物在一系列灭绝事件中消失了。但现在看来，情况似乎并非如此。',
    '伯吉斯页岩开始形成于“寒武纪大爆发”之后不久。在那一时期，大多数复杂动物的主要类群在短得惊人的时间里出现。5.6亿年前，大部分生物仍是单细胞或简单的细胞群落。随后，由于至今不明的原因，进化速度加快，生命大幅分化并变得越来越复杂。伯吉斯页岩的特别之处在于，它是最早同时含有软体部分印痕以及骨骼、外壳遗存的化石层之一，这极为罕见。',
    '虽然化石层是在山上发现的，这些动物最初却生活在海洋之下；后来海床隆起，形成了落基山脉。没有人确切知道它们为何保存得如此完好。一种可能是，生物很快被掩埋，而当时的环境又不利于分解软组织的细菌生存。',
    '最早研究伯吉斯页岩的人在截至1924年的14年中挖出了65000件标本。他们以为这些化石属于现存动物类群中已经灭绝的成员。后来发现，这个假设具有误导性，因为其中许多生物太过奇特，至今仍难以分类。',
    '欧巴宾海蝎就是一例。它长约8厘米（3英寸），有五只眼睛，身体由一系列叶状部分组成，尾巴呈扇形，并用长吻取食。',
    '这条长吻末端有一组抓握用的爪，能抓住食物并塞入口中。与此同时，Nectocaris看起来像水蛭，却有鳍和触手。最奇怪的是怪诞虫：古生物学家西蒙·康威·莫里斯于1979年重新检查沃尔科特的标本时描述了它。它有众多棘刺和触手，身体结构令人费解。科学家猜测，棘刺是帮助移动的腿，而触手用于进食。它就像一幅抽象画，最初连朝向都无法确定，更难判断哪边朝上、食物从哪个孔进入、又从哪个孔排出。',
    '古生物学家长期认为，许多伯吉斯页岩动物是进化实验的例子，也就是一些未能存活下来、也没有演化成其他类群或物种的全新生命形式。具有讽刺意味的是，怪诞虫成了一个反证式的例外。人们如今认为，它是现代节肢动物类群的祖先之一，这个类群包括苍蝇、蝴蝶、蜈蚣和螃蟹等动物。',
    '现在，另一个误解也被推翻了。美国耶鲁大学的彼得·范·罗伊及其同事近日在《自然》上指出，这些奇异软体动物的化石突然消失，并不表示发生了大灭绝，而只是使它们得以保存的特殊地方环境结束了。范·罗伊的研究团队在摩洛哥阿特拉斯山脉的一个地区，发现了伯吉斯页岩形成之后的另一批多样且有时古怪的软体生物化石，其中一件可能是有柄藤壶。这说明，此类复杂生命的进化一直在持续。伯吉斯页岩本身也仍在不断提供数量惊人、难以归类的生物，其发现速度超过了古生物学家的研究速度。对于这些奇妙的生命，世界仍有许多东西需要了解。'])

t = notes('p1-high-27')
a = split(t[0], '每个人都知道', '恐龙首次出现')
put('p1-high-27', [a[1], a[2], *split(t[1], '通过在它们之间分配劳动'),
    *split(t[2], '这与理论很好地匹配'),
    '令人惊讶的是，新的足迹类型出现得如此迅速，而且尺寸很快增大。奥尔森博士及其同事认为，原因可能是一种称为“生态释放”的现象。今天，当爬行动物到达没有竞争者的岛屿时，也能看到这种现象，尽管现代爬行动物通常体型较小。最显著的例子是印度尼西亚的科莫多岛，当地蜥蜴长得非常巨大，常被称为“龙”。换句话说，恐龙只有在竞争者被清除之后，才能繁盛起来。',
    '剩下的问题是，撞击发生在何处。地壳上似乎没有一个大坑的年龄是2.02亿年。当然，它也可能尚未被发现：古老的陨石坑会受到侵蚀和掩埋，并不总是容易找到。另一种可能是它已经消失。大陆地壳虽然大致长期存在，海床却不断被引起大陆漂移的构造过程重新循环。如今已经没有超过2亿年的海床，所以形成于海洋中的撞击坑到现在应已被吞没。',
    '不过，还有第三种可能：这个陨石坑已经为人所知，只是年代测错了。位于魁北克的曼尼古根“构造”被认为有2.14亿年历史。它非常巨大，直径约100公里，似乎是三到五个陨石坑中最大的一个；这些坑在相隔数小时内形成，当时一颗解体彗星的碎块接连撞击地球。这样的撞击理应对世界产生可察觉的影响，但2.14亿年前的岩石没有记录这种影响。因此，曼尼古根的定年可能有误，这将是下一步需要核查的事。'], headings={
    'The dinosaurs may have risen to power in as little as 10,000 years.': a[0]})

t = notes('p1-low-11')
a = split(t[0], '牛科动物在欧亚', '尽管体型和外观')
b = split(t[3], '非洲的麂羚')
put('p1-low-11', [*a, t[1], t[2], b[0],
    '非洲的麂羚属于麂羚亚科。它们通常体型小、独居，常生活在茂密的森林中。虽然主要吃草和树叶，但与大多数其他牛科动物不同，有人认为某些麂羚还吃昆虫和动物尸体，甚至捕杀小动物。',
    '叉角羚是北美新大陆草食反刍动物叉角羚亚科唯一的现存成员，外形和习性与旧大陆羚羊相似。欧洲人到来及随后草原被圈占，使它们的数量大幅减少，但从华盛顿州到墨西哥的北美广大地区，仍有相当数量的叉角羚。当狼或其他捕食者靠近，使它们警觉时，臀部的毛会竖起，突出那里的白色斑块。看到这个信号，整个群体就会以每小时超过60公里的速度疾驰逃走。'])

t = notes('p2-high-134')
a = split(t[0], '传统的提升装置')
b = split(t[1], '当车厢开始下滑时', '如此循环')
put('p2-high-134', [*a, b[0], b[1], b[2] + '从最基本的层面看，过山车就是这样一种利用重力和惯性，让列车沿蜿蜒轨道运行的机器。',
    '过山车有着悠久而迷人的历史。它的直接前身是16和17世纪在俄罗斯流行的冰滑梯。这种滑梯用木头建造，长而陡，表面覆盖冰。乘客沿梯子或台阶走到最高可达21米的顶端，坐进木制或冰块制成的雪橇，然后飞速滑下坡道。到达底部时，雪橇会冲进一堆沙子中停下。',
    '这个想法似乎随后传到了法国。当地较暖的气候会让冰在一年中大部分时间融化，因此法国人开始建造打蜡的滑梯。为了帮助雪橇下滑，他们加装了轮子，并于1817年首次将列车固定在轨道上。法国人继续发展这一构想，设计出更复杂的轨道布局，采用多节车厢和各种曲折弯道。',
    '美国第一座过山车于19世纪中叶建于宾夕法尼亚的山区，最初是为了方便把煤炭运到山下29公里外的铁路。轨道刚建成时，山脚的工人卸完煤，会把车厢系在一队骡子后面，由骡子将其拉回山顶。后来为了提高效率，骡子被蒸汽机取代。',
    '这些改进完成后不久，铁路公司修建了一条新隧道，使货运列车能更靠近煤矿。原来的过山车不再需要承担运煤任务，于是被改造成“观光游览”项目。游客花一美元，就能悠闲地乘车上山，然后经历一段直接冲下山、剧烈颠簸的行程。这很快取得了巨大成功，每年吸引数千名游客。',
    '这类观光项目持续兴盛，随后又出现了与今天类似的木制过山车。在美国各地热门游乐园中，包括纽约科尼岛的众多园区，这些过山车成了主要景点。到20世纪20年代，过山车发展如火如荼，全国约有2000座在运营。',
    '大萧条之后，过山车生产从20世纪30年代初开始衰退。但在70年代和80年代初，第二次过山车热潮重新振兴了游乐园行业，并带来一大批采用钢管结构的新型过山车。',
    '随后，在80年代余下的时间里，人们的兴趣再次减退；但自90年代初以来，游乐园行业又经历了一轮过山车热潮。新的弹射技术和其他技术进步，为设计师提供了丰富的选择，有些项目让人感觉仿佛在飞行。未来几年，我们可以期待世界各地的游乐园出现更多速度更快、高度更高、转弯更多的过山车。'])

put('p1-medium-115', [
    '世界上第一条建于大型河流下方的隧道，是伦敦泰晤士河隧道。',
    split(notes('p1-medium-115')[0], '十九世纪初')[1],
    notes('p1-medium-115')[1] + '然而，1807年，一群商人成立了泰晤士拱道公司，希望在河底开凿隧道。此前无人尝试，因而几乎没有可借鉴的经验。总工程师理查德·特里维西克是世界首台高压蒸汽机的设计者。工人起初进展顺利，但随后泥土涌入隧道，情况急转直下。最终，公司决定放弃：资金已经耗尽，特里维西克因接触河水而患病，这次尝试只证明了河底通道超出了当时采矿技术的能力。',
    '当时矿井里使用的机器只有水泵。要意识到还需要另一种能防止隧道顶面和侧壁坍塌的机器，必须有天才般的洞察力。法国人马克·布鲁内尔就是这样的人，他已成为英国最杰出的工程师之一。泰晤士拱道公司失败后不久，他在河岸发现一块腐木。用放大镜观察时，他发现里面有一种像虫子的生物。这种生物在木头中钻行时，把咬碎的木屑推入口中消化，再排出坚硬物质，衬在新钻出的通道内壁。布鲁内尔意识到，可以借用这种挖掘技术。他由此发明了隧道盾构，此后大多数大型隧道都以某种形式使用这种装置。它由一系列铁架组成，铁架可压向开挖面，并由一组水平木板支撑，防止开挖面坍塌。机器复杂且不易操作，但似乎能保护矿工。团队检查了河床下取得的土样，决定在靠近泥质河底、预期有黏土的位置挖掘，因为黏土比更深处的沙层坚实、安全。',
    '布鲁内尔于1825年开始施工，但问题很快显现。盾构本身运作良好，隧道却开始渗水。水泵工作时，这只是麻烦而非危险；可是水泵并不可靠，有时完全失灵，淹水越来越频繁，矿工常常必须逃命。即使能够工作，他们也抱怨经常头痛，因为通风系统不足，地下空气污浊。照明也是持续的难题：灯光微弱，矿工看不清操作，造成多次事故。最后，一些矿工还因为地下狭窄空间温度过高而离职。',
    '尽管屡遭挫折，隧道终于在1841年8月12日贯通到对岸。不过，布鲁内尔只取得了部分成功。数千名游客每人支付的一便士门票，几乎不足以偿还竣工所需政府贷款的利息。因此，始终没有足够资金把隧道改建成原计划供马车通行的道路。相反，通道白天挤满纪念品摊贩，夜间由无家可归者占据，最后终于关闭。',
    '直到19世纪60年代伦敦出现地下铁路，泰晤士隧道才真正发挥一定作用。东伦敦铁路公司于1869年将其买下，发现隧道状况极佳，立即将它投入向东行驶的客运列车使用。它由此成为伦敦地铁网络的一部分，并一直保留至今。'], subtitles=(1,))

t = notes('p1-low-72')
a = split(t[0], '在过去几个月中', '研究人员计划最终')
b = split(t[1], '事实上，布鲁克林项目')
c = split(t[2], '根据最近的研究')
d = split(t[3], '随着新鲜食品商店', '现在，越来越多')
put('p1-low-72', [a[1], a[2] + b[0], b[1] + c[0], c[1] + d[0], d[1],
    '现在，更多美国城市开始了解自己的食品供应分布。去年，美国农业部推出了一张标出全美各县食品商店位置的地图。经营私人咨询公司的玛丽·加拉格尔说，她的研究人员已经绘制了底特律、芝加哥、辛辛那提和华盛顿特区的食品商店地图，并把它们与健康统计数据联系起来。这些地图帮助城市确定食物荒漠的位置，有时还记录了食物荒漠居民罹患饮食相关疾病的比例更高。',
    '布鲁克林项目的不同之处在于，它由一个过去一年一直投入工作的五人本地志愿者核心团队运行，而不是由受过训练的学术研究人员主持。采集数据时，他们拿着预先印好的调查表走访各家商店，获得店主许可后，逐项核对销售产品并打勾。地图软件、具有GPS功能的智能手机、谷歌地图，以及一贯参与社会议题的开源在线地图OpenStreetMap，使这种数据收集和研究方式成为可能。古德柴尔德说，许多公民在线地图制作者都像布鲁克林食品协会志愿者一样，利用地图让官方关注地方问题。项目负责人希斯说，收集更多数据后，他们将比较不同社区，提出满足当地需要的方案，再提交纽约市官员。不过，网站目前尚未引起多少当地或官方关注。它刚上线不久，创建者还没有建立追踪访问者的系统。',
    '访问过该网站的专家持谨慎乐观态度。农业部经济学家米歇尔·弗·普洛格认为，这类详细信息可能非常有用；若再加入健康产品的价格数据，地图将更有助于居民和政策制定者。注册营养师、美国营养师协会发言人卡伦·安塞尔觉得网站导航令人困惑，但她认为，有了这些信息，团队就具备了建设更易用、对消费者更有帮助的网站的条件。她还建议，地图应让家中无法上网的人也能使用。布鲁克林学院布鲁克林研究中心主任格蕾琴·马内瓦尔指出，当地相当一部分居民家中没有互联网，另有8%使用拨号而非高速网络。希斯说，在线地图仍在完善中。下个月，他们将通过网络和电子邮件向城市食物花园协会等社区团体宣传；他也希望春季转暖能吸引新志愿者，帮助扩大知名度并完成调查，因为布鲁克林还有约三分之二区域尚未覆盖。'], headings={
    'Ordinary citizens have been using the internet to draw attention to the lack of healthy eating options in inner cities.': a[0]})

put('p1-low-84', [
    'TF在20世纪70年代成为零售业的成功企业，因为它准确把握了家居用品潮流，满足了当时追求时尚的年轻顾客的需求。但到2004年，门店经营不善，显然需要重新思考。创始人兼首席执行官Tibal Fisher决定以新品牌TF’s Nextstage调整重心，希望重新吸引那些曾带来早期成功、如今逐渐年长的顾客。他面向60岁以上消费者，推出专门帮助他们应对衰老相关问题的设备和小工具，包括屏幕易读的手机、握柄舒适的厨房工具，以及易于设置和调节的电子设备。市场调查结果十分积极，显示消费者大力支持这些产品。',
    '2007年，公司花费4000万美元改造门店，推出新品牌。每家店变得更舒适，并设有咖啡馆以增加客流。Tibal预测，只要把顾客吸引进店，产品自然会卖出去。但到2009年，这个想法显然失败了，门店一直空荡荡的。顾客抱怨新店像老年活动中心，提醒他们自己正在衰老。',
    '专家1：Donna Sturgess，葛兰素史克全球创新负责人。',
    '这个团队的顾客研究，是忽略消费者头脑中潜意识联想的典型案例。Tibal和管理层只看到了表面态度。由于这些态度只占消费者整体反应的一小部分，管理层不明白销量不佳的原因。企业必须理解，每位顾客都会在情感上与品牌建立联系，正是这些情感触发或阻碍购买。',
    '因此，多年来我们一直重视品牌背后的情感策略。辅助减重药物Alli（发音同“ally”，意为伙伴）就是一个好例子。它涉及一个高度情绪化的问题，所以营销时，我们遇到了与TF新门店相同的挑战：仅仅想到购买产品，就会提醒顾客自己有不愿面对的问题。TF’s Nextstage涉及年龄和体弱，Alli则涉及超重及其后果。消费者的负面感受可能使他们不愿开始或坚持节食。因此，经过广泛市场调查后，我们采取多项措施，在整个产品使用过程中融入情感因素。',
    '首先，我们选了一个听起来像热心伙伴的名字。我们还希望容器既美观又实用，不仅能装药，之后还能用于存放饮食指南和食谱。传统市场研究不太可能揭示这类想法，所以我们采用各种方法。即使是一对一访谈，或走进人们家中观察行为的民族志观察等简单方法，也能提供有价值的数据。',
    '专家2：Alex Lee，OXO International总裁，该公司生产OXO Good Grips家居用品。',
    '这家零售商只要牢记一条适用于一般消费者、尤其适用于60岁以上人群的原则，就能重回正轨：吸引他们的是与自己希望成为的那类人相联系的品牌，而不是与实际的自己相联系的品牌。因此，冲浪装备广告展示的是冲浪者，而不是穿着这些产品去购物的城市居民。',
    '几年前，我们想了解“让物品更易用”的设计理念能在多大程度上帮助公司从核心的厨房工具业务拓展至其他产品，这让我再次想到这条原则。我们组织焦点小组，让参与者看人物照片，挑出他们认为会使用和不会使用我们产品的人。大家始终把看起来健康的人归为用户，把显老、无趣的人归为非用户。但这些本身都拥有我们产品的参与者，外表其实更像后一类人。',
    '开发新设计时，我们充分考虑老年用户以及视力或手部灵活性下降者的需求，但仍努力提供能吸引二十多岁和三十多岁人群的产品。我们认为，把产品称作辅助工具，只会损害品牌在顾客心中的形象。因此，我们追求让尽可能广泛的人群都能舒适使用产品的“通用设计”理念，却从不在营销定位中明确宣扬它。',
    '我们发现，市场调查不必非常复杂。例如，我们在办公楼大堂进行简单调查，用免费产品换取人们的意见。有人可能说这不科学，但我们用这种方式获得过很好的洞见。有时，最重要的信号来自管理者自身的直觉。对Tibal Fisher而言，直觉本可告诉他调查和焦点小组未能揭示的事情：60岁以上的人，不会支持一家期待他们按年龄行事的企业。'], credits=(3, 7))

t = notes('p1-low-30')
put('p1-low-30', ['历史表明，向奥克兰大学捐款具有重要价值。', *t[:3],
    '现代首次公开募款活动发生在20世纪60年代，当时Alan Highet兴建了学生会综合楼。1983年，时任校监Henry Cooper又发起募款，为大学百年校庆筹集了80万美元。这些现代活动继承了以往成功的经验，也加入了新特点：除了继续重视个人捐赠，还强调拉近大学与企业的关系，并专门向商业部门争取捐款。',
    '在这些成功的基础上，学校发起了目前的“Leading the Way”活动，旨在为全校争取支持，重点筹集资金以招募、支持和留住最优秀的教职员工。这项活动把慈善捐赠提升到了新水平，也改变了人们的预期。大学投入大量时间和精力，设计新的募款方式，既面向本地社区，也借鉴世界其他地区的活动。考虑到新西兰人热爱旅行，学校还把目标投向目前居住海外的校友。',
    '对外关系主任John Taylor说：“我们学到的是，募款活动必须融入大学的战略规划……随着讨论不断深入，我们意识到，通过突出高质量研究的潜在益处，可以对新西兰的未来产生变革性影响。”他举例说，一笔450万美元的捐赠被用于在Leigh海岸的大学海洋科学实验室建立信息中心。他强调，这次筹款能够如此成功，部分原因在于当时的宣传突出说明了项目带给公众的益处。',
    '在财务方面，副校长Stuart McCutcheon解释说，募款活动中发现的一个缺陷，反而带来了意外的好运。他说：“在建立这些新募款系统的过程中，我们发现，大量给大学的捐赠此前没有通过发展办公室记录……活动期间，这类捐赠每年约有1000万美元。”这个错误带来的好消息是，在最近的校监晚宴上，学校宣布将目标从1亿美元提高到1.5亿美元，并计入所有来源的慈善支持。这与Gillies最初的3000美元捐赠相比，已经走过了很长的路。',
    '慈善捐赠：为有益的事业提供资金或资源。'], subtitles=(1,), footnotes=(9,))

t = notes('p1-low-45')
a = split(t[0], '研究团队随后')
b = split(t[1], 'Jerome Siegel')
c = split(t[2], '关于昼夜节律')
d = split(t[3], '与工业化人群相比', '此外，这些部落')
put('p1-low-45', [*a, b[0], b[1] + '科学家记录到，人们的精力常在下午中段下降。有人认为，这是因为我们压抑了自然的午睡欲望。', *c,
    '西格尔及其合著者进一步考察了温度的重要性。他们发现，温度也有很大作用，不过在影响睡眠模式方面，比光照略逊一筹。他们写道：“无论冬季还是夏季，睡眠通常发生在降温期间，醒来的时间则通常接近每日升温趋势的高点。”',
    d[1] + '西格尔因此提出，模仿自然环境的某些方面，可能有助于治疗一些睡眠障碍。',
    d[2].replace('几乎无人超重', '没有一人超重')])

t = notes('p1-medium-20')
a = split(t[4], '新版 PDF 随后介绍 nylon')
b = split(t[5], '加入 starch')
put('p1-medium-20', [t[0].replace('新版 PDF 直接说', ''), t[1].replace('新版 PDF 说 ', ''),
    t[2].replace('新版 PDF 强调 ', ''), t[3], a[0],
    '20世纪30年代，第一种人造纤维尼龙诞生了。它的发明者是美国杜邦公司的化学家华莱士·卡罗瑟斯（1896—1937）。他发现，在适当条件下，两种特定化学品会形成聚合物；这种聚合物可以从小孔中挤出，再拉成长而有光泽的丝线，像丝绸一样用于纺织。尼龙最初用于制作第二次世界大战期间美军的降落伞。战后，它在长筒袜制造中完全取代了丝。',
    '继尼龙之后，又出现了许多其他合成纤维，包括奥纶、阿克利纶和涤纶。今天，大多数衣物都由棉、羊毛等天然纤维与人造纤维混纺而成，使织物更容易护理。', *b])

t = notes('p1-low-113')
put('p1-low-113', [
    '在21世纪，即使最博学的人也几乎不可能通晓一切。但就在18世纪，还有一些人的知识涵盖了当时可获得的大部分信息。本文是对其中一位人物传记的书评。',
    *t[1:5], t[5] + '从1819年起，他还担任《航海年历》的负责人和经度委员会秘书。',
    '杨是传记的理想题材，但也令作者望而生畏。很少有人在如此多的技术领域作出这么多贡献。Robinson希望向非科学背景的读者介绍杨的工作和生活；他成功了，对技术内容，尤其是光学和埃及象形文字，作了清楚的说明。一些读者会像Robinson一样钦佩杨的成就，另一些人则会像某些历史学家一样，把他看作涉猎广泛却不够专精的人。然而，尽管材料丰富，读者最终仍难以真正了解杨的私人面貌。书中只偶尔显现他顽皮的一面：在医学讲义笔记里涂写希腊语和拉丁语句子，将一位年轻女子写在凉亭墙上的诗句译成希腊哀歌体。他进入上流社会，观看戏剧，学习舞蹈和长笛，也精于骑术。但相较于生动的事业和研究，他的个人生活显得苍白。',
    '杨于1804年与Eliza Maxwell结婚。按Robinson的说法，他们婚姻幸福，她也欣赏他的工作。我们对她的了解，几乎仅限于她在激烈的光学争论中支持丈夫，以及在丈夫的医学生涯迟迟没有起色时担心经济状况。关于杨与父母之间复杂关系的证据，保存下来很少；Robinson也没有把杨非凡头脑的形成归功于他们。尽管缺乏私人生活细节，任何对“天才意味着什么”感兴趣的人，都应该读这本书。'])

t = notes('p2-medium-146')
put('p2-medium-146', [*t[:3],
    '政府和私人搜寻队仔细搜查了该地区，却再无目击记录。袋狼似乎像往常一样躲回了巢穴，而许多人坚持认为这个巢穴只存在于想象中。另一些人不赞同：自袋狼被认为灭绝以来，已经有4000多次声称目击的报告，如今每年向当局报告的平均数量达到150次。它究竟是否还存在？连专家也意见不一。',
    '塔斯马尼亚大学动物学副教授Randolph Rose说，他曾梦想见到袋狼，如今却确信梦想不会实现。保护工作者普遍认为，种群少于1000只的动物，会在60年内走向灭绝。他说：“60年前，我们知道的袋狼只剩一只，就在霍巴特动物园。相信我，袋狼已经消失了。”但塔斯马尼亚博物馆动物学馆长David Pemberton博士指出，虽然科学观点认为维持物种需要较大种群，佛罗里达美洲狮即使只剩十来只，存在近亲繁殖问题，也依然存活。动物出了名地善于隐藏。带有“原始腿”的奇特鱼类腔棘鱼，原先被认为已在7亿年前与恐龙一起灭绝，直到1938年，南非海岸外的鲨鱼网把一条标本拖上水面。',
    '野生动物生物学家Nick Mooney承担着调查所有所谓袋狼目击报告的艰难任务。2005年2月下旬，有人首先向他咨询一组据称由游客拍摄的袋狼数码照片是否真实。Mooney说：“仅从表面看，这次目击陈述及作为证据提交的照片，算是我见过最有说服力的物种存活案例之一。”其他许多“目击”是骗局，许多真诚的搜寻者也被执念影响。他说，这是一种盲目相信某物存在的乐观，而不是怀疑某物不存在的态度：当某个动物穿过道路时，人们不是想“那是什么”，而是断定“那就是袋狼”。',
    '不过，Mooney仍认真对待所有目击陈述。他说：“我从不试图让人难堪。但我接到电话后没有立即收拾汽车出发，常被当成是在嘲笑他们。那些执着的人认为袋狼就在外面，却看到我这样职位的人没有出去搜寻，就会生气。”',
    t[5]])


# Independent bilingual review corrections; these do not change source content.
CORRECTIONS = {
    'p1-high-211': {'年轻的西兰人': '年轻的新西兰人',
        '头骨比科尔迈耶博士认为的年龄大约 200 年': '头骨的年代比科尔迈耶博士原先估计的还要早约200年'},
    'p1-high-216': {'引入的药剂': '引入的生物', '生物控制的药剂': '生物防治因子', '生物药剂': '生物防治因子'},
    'p1-low-11': {' and ': '和', '大规模建造的野牛': '体格魁梧的野牛',
        '浏览和放牧': '啃食枝叶和食草', '全速飞行': '全速奔逃', '非领土性的': '不具有领地性的', '用嘴唇和下切齿': '用上唇和下切齿'},
    'p1-low-30': {'副校长Stuart McCutcheon': '校长Stuart McCutcheon'},
    'p3-medium-154': {'多数情况下': '在许多情况下'},
}
for exam_id, replacements in CORRECTIONS.items():
    for index, text in enumerate(RECIPES[exam_id]['paragraphs']):
        for old, new in replacements.items():
            text = text.replace(old, new)
        RECIPES[exam_id]['paragraphs'][index] = text
for index in (4, 5):
    RECIPES['p2-high-201']['paragraphs'][index] += '”'
RECIPES['p1-low-138']['paragraphs'][7] = RECIPES['p1-low-138']['paragraphs'][7].rstrip('；') + '。'


def apply():
    baseline = json.loads((FIXTURES / 'baseline-audit.json').read_text(encoding='utf-8'))
    expected = {row['id'] for row in baseline['unresolved']}
    assert set(RECIPES) == expected, (set(RECIPES) ^ expected)
    for entry in json.loads((FIXTURES / 'source-sync.json').read_text(encoding='utf-8')):
        assert hashlib.sha256(Path(entry['source']).read_bytes()).hexdigest() == entry['sourceSha256'], entry['source']
    report = {'source': str(SOURCE), 'exams': [], 'originalUnresolved': sum(len(x['labels']) for x in baseline['unresolved'])}
    for exam_id, recipe in RECIPES.items():
        ep = SOURCE / 'reading-exams' / f'{exam_id}.js'
        xp = SOURCE / 'reading-explanations' / f'{exam_id}.js'
        prefix, exam, suffix = load(ep)
        xprefix, explanation, xsuffix = load(xp)
        assert len(exam['passage']['blocks']) == 1
        block = exam['passage']['blocks'][0]
        key = 'html' if 'html' in block else 'bodyHtml'
        before = block[key]
        original_html_hash = hashlib.sha256(before.encode()).hexdigest()
        unchanged_exam = {key: value for key, value in exam.items() if key != 'passage'}
        matches = list(re.finditer(r'<(p|h4|h5)\b([^>]*)>(.*?)</\1>', before, re.S | re.I))
        rows, changes = [], []
        pnumber = 0
        body_number = 0
        used_headings = set()
        for match in matches:
            tag, attrs, inner = match.groups()
            english = plain(inner)
            if not english or english.startswith(('You should spend', 'Compiled, formatted')):
                continue
            if tag != 'p':
                if english not in recipe['headings']:
                    continue
                translated = recipe['headings'][english]
                used_headings.add(english)
                target = f'{exam_id}-heading-{len(used_headings)}'
                label, kind = '小标题译文', 'heading'
            else:
                pnumber += 1
                translated = recipe['paragraphs'][pnumber - 1]
                target = f'{exam_id}-p{pnumber}'
                if pnumber in recipe['subtitles']:
                    label, kind = '导语译文', 'subtitle'
                elif pnumber in recipe['footnotes']:
                    label, kind = '注释译文', 'footnote'
                elif pnumber in recipe['credits']:
                    label, kind = '专家介绍译文', 'credit'
                else:
                    body_number += 1
                    label, kind = f'Paragraph {body_number}', 'body'
            old_id = re.search(r'\bid=[\"\x27]([^\"\x27]+)', attrs)
            if old_id:
                target = old_id[1]
            else:
                changes.append((match.start(), f'<{tag} id="{target}"'))
            assert translated.strip(), (exam_id, target)
            rows.append(dict(paragraphId=target, blockId=block['blockId'], label=label,
                             text=translated.replace('\\*', '*'), sourceText=english, kind=kind))
        assert pnumber == len(recipe['paragraphs']), (exam_id, pnumber, len(recipe['paragraphs']))
        assert used_headings == set(recipe['headings']), (exam_id, set(recipe['headings']) - used_headings)
        for offset, replacement in reversed(changes):
            tag_match = re.match(r'<(?:p|h4|h5)', before[offset:])
            before = before[:offset] + replacement + before[offset + tag_match.end():]
        block[key] = before
        original_notes = explanation['passageNotes']
        explanation['passageNotes'] = [{k: row[k] for k in ('label', 'text', 'paragraphId', 'blockId')} for row in rows]
        for folder, data, pre, post in [('reading-exams', exam, prefix, suffix),
                                       ('reading-explanations', explanation, xprefix, xsuffix)]:
            (ROOT / 'assets/generated' / folder / f'{exam_id}.js').write_text(
                pre + json.dumps(data, ensure_ascii=False, indent=2) + post, encoding='utf-8', newline='\n')
        report['exams'].append(dict(examId=exam_id, sourceExamSha256=hashlib.sha256(ep.read_bytes()).hexdigest(),
            sourceExplanationSha256=hashlib.sha256(xp.read_bytes()).hexdigest(),
            originalHtmlSha256=original_html_hash,
            unchangedExamSha256=hashlib.sha256(json.dumps(unchanged_exam, ensure_ascii=False, separators=(',', ':')).encode()).hexdigest(),
            questionExplanationsSha256=hashlib.sha256(json.dumps(explanation['questionExplanations'], ensure_ascii=False, separators=(',', ':')).encode()).hexdigest(),
            originalNotes=original_notes, alignedParagraphs=rows,
            disposition='Superseded as a set by the reviewed, paragraph-specific translations below.'))
    report['translatedNodes'] = sum(len(exam['alignedParagraphs']) for exam in report['exams'])
    output = ROOT / 'developer/tests/e2e/reports/reading-source-alignment-audit.json'
    output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    fixture = ROOT / 'developer/tests/fixtures/reading-source-alignment.json'
    fixture.parent.mkdir(parents=True, exist_ok=True)
    fixture.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'exams': len(report['exams']), 'translatedNodes': report['translatedNodes'],
                      'originalUnresolved': report['originalUnresolved']}, ensure_ascii=False))


if __name__ == '__main__':
    apply()
