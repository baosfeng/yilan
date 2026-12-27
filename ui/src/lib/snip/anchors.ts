/** dev mock 直达视图 → 原型 data-od-id 映射（anchors 任务脚本 prototype-parity.mjs 用 ?overlay=demo&…&demo=<view> 对表）。
 *  同一份生产模板服务全部视图，因此锚点 id 按 demo 视图取值；demoView=null（真实运行）时不输出 data-od-id。 */
export type AnchorMap = Record<string, string>;

const select = {
  root: "sos-root", desk: "sos-desk", veil: "sos-veil", hot: "sos-hot", hotTag: "sos-hot-tag",
  sel: "sos-sel", sizeTag: "sos-size-tag", hint: "sos-hint", hintDim: "sos-hint-layer", stage: "sos-stage",
  mag: "sos-mag", magLens: "sos-mag-lens", magRead: "sos-mag-read", pointer: "sos-pointer", toast: "sos-toast",
};
const windowAnchors = {
  root: "sow-root", desk: "sow-desk", veil: "sow-veil", hot: "sow-hot", hotTag: "sow-hot-tag",
  sel: "sow-sel", sizeTag: "sow-size-tag", hint: "sow-hint", hintMain: "sow-hint-text", hintDim: "sow-hint-layer",
  stage: "sow-stage", pointer: "sow-pointer", toast: "sow-toast",
};
function annotate(prefix: string) {
  return {
    root: `${prefix}-root`, desk: `${prefix}-desk`, sel: `${prefix}-sel`, annLayer: `${prefix}-ann-layer`,
    sizeTag: `${prefix}-size-tag`, hint: `${prefix}-hint`, hintDim: `${prefix}-toolchip`, stage: `${prefix}-stage`,
    tbAnchor: `${prefix}-tb-anchor`, toolbar: `${prefix}-toolbar`, toolRect: `${prefix}-tool-rect`,
    toolArrow: `${prefix}-tool-arrow`, toolText: `${prefix}-tool-text`, actUndo: `${prefix}-act-undo`,
    actRedo: `${prefix}-act-redo`, actCancel: `${prefix}-act-cancel`, actCopyonly: `${prefix}-act-copyonly`,
    actCommit: `${prefix}-act-commit`, toast: `${prefix}-toast`,
  };
}
const text = {
  ...annotate("sot"), inlineText: "sot-inline-text",
};
const pinEdit = {
  root: "ope-root", desk: "ope-desk", sel: "ope-sel", pinEditContent: "ope-content", annLayer: "ope-ann-layer",
  sizeTag: "ope-size-tag", pinEditChip: "ope-chip", stage: "ope-stage", tbAnchor: "ope-tb-anchor",
  toolbar: "ope-toolbar", actUndo: "ope-act-undo", actRedo: "ope-act-redo", actClear: "ope-act-clear",
  actCancel: "ope-act-cancel", actSave: "ope-act-save", toast: "ope-toast",
};
const ocrCommon = {
  desk: "", paper: "", docSheet: "", sel: "", sizeTag: "", hint: "", stage: "", toast: "",
};
/** overlay-hints 原型只有 19 个锚点、没有 soh-stage；构建时去掉 stage 以对齐原型锚点集合。 */
function hintsAnchors(): AnchorMap {
  const map: AnchorMap = { ...annotate("soh"), hints: "soh-hints" };
  delete map.stage;
  return map;
}
export const DEMO_ANCHORS: Record<string, AnchorMap> = {
  select,
  window: windowAnchors,
  annotate: annotate("soa"),
  options: annotate("soo"),
  hints: hintsAnchors(),
  text,
  "ocr-flow": {
    root: "sof-root", desk: "sof-desk", paper: "sof-paper", docSheet: "sof-doc-sheet", sel: "sof-sel",
    sizeTag: "sof-size-tag", hint: "sof-hint", hintDim: "sof-phase-label", stage: "sof-stage",
    flowCard: "sof-flow-card", flowHead: "sof-flow-head", stateRunning: "sof-state-running",
    stateDone: "sof-state-done", stateContinuous: "sof-state-continuous", stateFail: "sof-state-fail", toast: "sof-toast",
  },
  "ocr-panel": {
    root: "ocr-root", desk: "ocr-desk", paper: "ocr-paper", docSheet: "ocr-doc-sheet", sel: "ocr-sel",
    sizeTag: "ocr-size-tag", hint: "ocr-hint", stage: "ocr-stage", reopen: "ocr-reopen", ocrPanel: "ocr-panel",
    ocrHead: "ocr-head", ocrRunning: "ocr-running", ocrError: "ocr-error", ocrBody: "ocr-body", toast: "ocr-toast",
  },
  scroll: {
    root: "osc-root", desk: "osc-desk", sel: "osc-sel", sizeTag: "osc-size-tag", scrollPreview: "osc-preview",
    hint: "osc-hint", hintDim: "osc-phase-label", stage: "osc-stage", scrollCard: "osc-card",
    scrollStateRunning: "osc-state-running", scrollStateDone: "osc-state-done", toast: "osc-toast",
  },
  multi: {
    root: "omu-root", desk: "omu-desk", multiSvg: "omu-svg", region1: "omu-region-1", region2: "omu-region-2",
    region3: "omu-region-3", regionAdd: "omu-region-add", hint: "omu-hint", hintDim: "omu-phase",
    multiBar: "omu-bar", multiCount: "omu-count", multiMerge: "omu-merge", multiClear: "omu-clear", toast: "omu-toast",
  },
  delay: {
    root: "sod-root", desk: "sod-desk", countdown: "sod-countdown", menupop: "sod-menupop", cdCard: "sod-card",
    cdNum: "sod-num", cdCopy: "sod-copy", cdHint: "sod-hint", delaySeg: "sod-seg", delay3: "sod-delay-3",
    delay5: "sod-delay-5", delay10: "sod-delay-10", delayStart: "sod-start", toast: "sod-toast",
  },
  quick: {
    root: "soq-root", desk: "soq-desk", sel: "soq-sel", sizeTag: "soq-size-tag", pickToast: "soq-pick-toast",
    pickCode: "soq-pick-code", pickX: "soq-pick-x", quickCard: "soq-card", quickHead: "soq-head",
    quickActions: "soq-actions", quickNotice: "soq-notice", quickHint: "soq-hint", reopen: "soq-reopen", toast: "soq-toast",
  },
  "pin-edit": pinEdit,
  // dev 原型预览组件（PinShowcase / SnipSpec / 浮层组件）在各自模板里静态带锚点；此处仅占位避免误判。
};

/** 原型文档图层（OCR 视图的选区底文档）：dev demo 隐藏占位，用于 parity 锚点。 */
export function isMockDesktopView(view: string | null): boolean {
  return view === null || Object.prototype.hasOwnProperty.call(DEMO_ANCHORS, view) || view === "ocr-flow" || view === "ocr-panel";
}

// 删除未使用占位（保持文件聚焦）。
void ocrCommon;
