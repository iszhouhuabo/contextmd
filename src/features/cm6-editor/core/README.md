# CM6 所见即所得编辑核心

`core/` 为 Markdown 实时预览提供通用的源码显示策略、原子范围和编辑边界命令。
核心不负责具体语法的视觉渲染；各预览模块负责根据语法树和文档内容生成相应的装饰与交互组件。

## 模块结构

| 模块 | 职责 |
| --- | --- |
| [nodePolicy.ts](nodePolicy.ts) | 按 Lezer 节点名定义源码显示策略 `RevealPolicyKind` |
| [revealState.ts](revealState.ts) | 计算选区对应的源码揭示范围，维护 `revealState` |
| [hiddenRanges.ts](hiddenRanges.ts) | 通过 `hiddenRangeSource` Facet 聚合隐藏范围，统一生成视觉装饰和 `EditorView.atomicRanges` |
| [boundaryCommands.ts](boundaryCommands.ts) | 标题、列表、引用、转义及换行等结构的编辑边界命令 |
| [types.ts](types.ts) | 范围、相交、合并与视口等几何工具 |
| [exportMode.ts](exportMode.ts) | 导出模式的共享状态 |
| [selectionCoordinator.ts](../selection/selectionCoordinator.ts) | 协调鼠标拖选、选区表面及选区绘制策略 |
| [selectionIntent.ts](../selection/selectionIntent.ts) | 标记选择事务的交互意图 |
| [selectionGeometry.ts](../selection/selectionGeometry.ts) | 封装 CM6 坐标与浏览器 caret 命中接口 |

## 源码显示策略

- `reveal-on-selection`：强调、删除线、行内代码和链接等行内标记在折叠光标进入范围时显示源码；非空选区保持渲染状态。
- `always-hidden`：标题标记、分隔线、Setext 下划线及链接引用定义等结构标记保持隐藏和原子语义，不应影响正文的点击定位。
- `widget`：列表标记、任务复选框、引用标记等由样式或交互组件呈现，而非显示原始字符。
- `atomic-block`：代码围栏、表格、图片、数学表达式及 Mermaid 图表等可隐藏整个范围。数学表达式通过文本扫描发现，Mermaid 通过代码围栏的语言信息识别，普通围栏收集器排除 Mermaid，避免重复注册。

反斜杠转义不属于 `reveal-on-selection`：前导反斜杠保持隐藏，标点以裸字符显示，`escapeBoundaryDeletion` 将转义对作为整体删除。缩进代码块不使用围栏式隐藏渲染。

## 不变式

1. **普通文档行保持可寻址。** 空段落使用正行高，可通过点击和方向键到达；紧凑空行仅改变 CSS 行高，不改变文档内容或光标位置。
2. **隐藏范围不跨换行符，`atomic-block` 除外。** 整行隐藏的结构按物理行拆分；代码围栏等块级范围可以包含换行符。
3. **统一的原子范围来源。** 所有预览模块通过 `hiddenRangeSource` 注册范围，由 `hiddenRangesEngine()` 提供统一的 `EditorView.atomicRanges`。
4. **块间距由行内布局表达。** 使用 line decoration 的 CSS padding 维持可寻址几何，避免无归属物理行的 margin 空隙。折叠的结构性围栏行由对应模块处理。
5. **纵向移动遵循 CM6 的文档几何。** 正文使用 CM6 原生的纵向移动行为；结构组件在各自边界处理事件。

## 原子范围与视觉装饰

`HiddenRange.presentation` 独立于原子语义：

- `replace`：通过 `Decoration.replace` 隐藏原始文本。
- `preserve-text`：在物理行起始的连续隐藏标记（如 `> # **标题**`）保留可寻址文本节点，并以样式压缩显示宽度，以稳定换行和选区坐标。
- `external`：仅向核心注册原子范围，视觉装饰由对应预览模块生成，例如代码围栏、表格、图片、数学及 Mermaid。

前缀链归一化在遇到首个可见字符、整行隐藏、跨行范围或外部组件时停止。跨行视觉替换由对应模块的 StateField 提供，而非核心的 ViewPlugin 装饰集合。

## 选区与结构编辑

选区协调器记录交互意图、指针状态与当前表面。实时预览可根据聚焦状态、选区几何及所在组件选择浏览器原生 Range 或 CM6 selection layer。普通正文的跨行、多选区和未挂载的范围使用 CM6 的虚拟化支持，macOS WebView 中完全可见的单选区也可采用原生选区；代码块可以采用组件对应的原生选区策略，表格单元格使用原生 DOM 选区并通过协调器管理外层选区。

各结构模块保留独立的布局和编辑实现：

- [codeBlockPreview.ts](../codeBlockPreview.ts)：管理围栏隐藏范围、块内全选及围栏点击定位；块边界删除命令和事务过滤器维护围栏结构。
- [tablePreview.ts](../tablePreview.ts)：管理表格单元格编辑、软换行、事件边界及连续纵向导航的目标横坐标。
- [imagePreview.ts](../imagePreview.ts)、[mathPreview.ts](../mathPreview.ts) 和 [mermaidPreview.ts](../mermaidPreview.ts)：管理各自的替换组件、隐藏范围和源文本呈现。

带 `data-xmd-hidden-source` 的节点属于编辑器坐标模型，而非渲染文档的语义内容。HTML 导出及便携剪贴板通过 [hiddenSourceDom.ts](../../../lib/hiddenSourceDom.ts) 清理这些节点。

## 已知限制

图片隐藏范围由 EditorState 中可同步判断的信息生成。异步图片解析失败时，预览可能回退显示源码，但该区域仍保持原子语义，因为异步解析结果保存在 ViewPlugin 的缓存中。

## 开发与测试

从仓库根目录执行 `npm run test:run` 运行单元测试，或执行 `npm run test:e2e` 运行浏览器交互测试。单元测试覆盖策略、范围聚合及编辑边界，浏览器测试覆盖选区、光标定位、剪贴板等交互；需要真实布局几何的行为适合通过浏览器测试检验。
