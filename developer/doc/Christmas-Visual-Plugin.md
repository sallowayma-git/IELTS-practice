# 圣诞活动视觉插件接入

## 活动规则与控制层

纯静态运行，无服务器、远程配置或存储迁移。浏览器本地时间 `[2026-12-22 00:00, 2026-12-29 00:00)` 启用；2027 年不重复。设备时间是判断依据。每 60 秒、本地午夜、页面恢复可见或获得焦点时复核；休眠后恢复时纠正。

`js/runtime/seasonalEvent.js` 中 `config.enabled` 是构建期总开关。`AtlasSeasonalEvent.getState()` 返回 `{ id, eligible, status, preview, error }`；status 为 inactive/loading/active/ordinary/fallback。`eligible` 表示活动日期命中，active 表示圣诞皮肤正在展示，ordinary 表示活动仍有效但用户选择了普通主题。

`AtlasSeasonalEvent.refresh()` 手动复核并允许重试失败的插件；缺失素材不会每分钟重复请求。`destroy()` 清理活动监听器、计时器和皮肤，恢复普通主题。pagehide 暂停控制器、pageshow 恢复，支持往返缓存。

## 你需要修改的入口

1. `assets/christmas-2026/christmasVisual.js`：注册视觉插件。
2. `assets/christmas-2026/christmas-visual.css`：添加整套皮肤样式。
3. 发布素材集中在 `assets/christmas-2026/`。WebP 采用小写短横线文件名，CSS 使用同目录的 `url("./文件名.webp")`，JS 使用 `assets/christmas-2026/文件名.webp`。构建根据这两处引用登记素材，拒绝未被引用的文件。源图、预览截图和素材加工脚本留在开发目录。

当前入口已有正式皮肤。以下是插件生命周期的最小接口示例。

```js
(function register(global) {
    const visuals = global.AtlasSeasonalVisuals = global.AtlasSeasonalVisuals || {};
    visuals.christmas2026 = {
        mount({ host, signal, reducedMotion }) {
            // 在 host 中创建场景；初始化不启动动画。
            // mount 同步返回控制器，不要返回 Promise。
            // reducedMotion 是初始偏好；之后由 setMotionEnabled 接收动态变化。
            let disposed = false;
            let frame = null;
            function stop() {
                if (frame !== null) cancelAnimationFrame(frame);
                frame = null;
            }
            function draw() {
                frame = null;
                if (disposed || signal.aborted) return;
                // 绘制场景。
                frame = requestAnimationFrame(draw);
            }
            signal.addEventListener('abort', stop, { once: true });
            return {
                setMotionEnabled(enabled) {
                    stop();
                    if (enabled && !disposed && !signal.aborted) frame = requestAnimationFrame(draw);
                },
                destroy() {
                    if (disposed) return;
                    disposed = true;
                    stop();
                    signal.removeEventListener('abort', stop);
                    // 释放 resize 监听器、timer、WebGL geometry/material/renderer 等。
                    host.replaceChildren();
                }
            };
        }
    };
})(window);
```

`host` 默认 fixed、覆盖视口、z-index:0、pointer-events:none、aria-hidden，位于业务内容下方。挂载期间 hidden；控制器确认接口和初始动效设置成功后，暂停普通背景、添加活动属性、显示 host。mount 内需要测量尺寸时使用窗口尺寸，不依赖 hidden host 的布局尺寸。

初始化抛错时，插件必须自行释放尚未返回的资源；可用 signal 取消异步工作。异步任务必须检查 signal.aborted，不能在退出后添加全局 DOM。后续动画错误也应自行停止并清理；控制层能捕获加载、mount、setMotionEnabled 和 destroy 的同步异常，不能拦截任意异步代码中的错误。

## CSS 与业务边界

所有皮肤规则必须限定在 `body[data-seasonal-event="christmas-2026"]` 下，不写全局 `:root`，不直接修改 html[data-theme] 或用户设置。该标记仅在 mount 成功后存在；样式文件加载时、回退后、活动外均不得改变普通页面。

皮肤需覆盖自身背景（包括 body 背景）、卡片、导航、按钮等希望替换的表面。原主题的 html[data-theme] 保留并可变化；作用域内的皮肤规则必须正确覆盖其选择器特异性，避免活动中切主题导致配色泄漏。保留成功/错误/禁用等状态的辨识度。

保留业务 DOM 的 ID、class、事件、层级和布局；插件只在 host 内增加装饰。不要访问 AppData、练习会话、成绩、题库或 postMessage。不要修改阅读/听力练习窗口。

活动期间默认展示圣诞皮肤。点击「恢复我的主题」会立即恢复已保存的背景；直接选择其他普通主题会立即应用并保存。主题弹窗始终允许在活动有效期内用「使用圣诞皮肤」切回。普通主题优先的选择保留在当前页面内，焦点和日期复查不会抢回显示权，刷新页面会重新应用活动默认值。圣诞皮肤的切换不写入普通主题偏好。恢复普通主题时移除活动样式并释放视觉插件资源，重新选中圣诞皮肤时再挂载。不要在插件中调用 switchBgTheme('christmas')。

## 本地预览、构建和检查

- 在 file:// 或 localhost、127.0.0.1、[::1] 的 HTTP(S) 地址添加 `?christmasPreview=1` 可忽略日期预览；公网域名忽略该参数。预览仍遵循 enabled 总开关。
- 在页面加载前提供测试插件，或修改视觉入口后重新构建。运行中注册插件后可调用 AtlasSeasonalEvent.refresh()。
- 执行 `node scripts/build-bundles.mjs`，不要手改 bundle。生成独立 christmas-visual.bundle.js；脚本和 CSS 只在活动命中时加载，失败保留普通页面。
- 文件资源无需 fetch/ES module，可通过 file:// 离线加载。原背景不与节日背景并行渲染；隐藏页面和减少动态效果时静止展示。
- 运行 `node --test developer/tests/js/seasonalEvent.test.js developer/tests/js/threeBackgroundScheduling.test.js`，以及 README 要求的静态、重置、套题回归。
- 运行 `python developer/tests/e2e/christmas_event_flow.py`，使用测试视觉验证 HTTP/file:// 的启用、主题保存、到期恢复和缺失素材回退；不会修改系统时间。
- 活动期外运行 `python developer/tests/e2e/christmas_visual_runtime.py`，对比真实皮肤与普通页面的请求、导航和主线程开销，检查高分屏画布上限及练习记录在卸载、重载后是否保留。
- release.ps1/release.sh 打包同目录的生成 bundle、CSS 和 WebP，并排除插件源码。通用活动控制层继续随启动 bundle 发布。ZIP 检查对照构建清单确认没有缺失素材或多余过程文件。

真实皮肤验收：活动外外观不变；活动中可点击题库、设置和弹窗；移动端无遮挡；切主题后圣诞样式稳定；活动结束恢复最新普通背景；隐藏/减弱动效不跑循环；退出后无残留 DOM、监听器或 GPU 资源。
