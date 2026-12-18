/// 卡片预览切段（M16.2 · G5 高亮 / G14 特殊符号）。
///
/// 下标按 Unicode 标量（Array.from 逐码点），与 core 的 chars().count() 同口径。
/// 只做显示层变换：不改存储，也不影响复制内容。
export interface PreviewSegment {
  text: string;
  mark: boolean;
}

/// 把 preview 按高亮范围和特殊符号切成纯文本段（Svelte 逐段输出文本 / <mark>，不经 HTML）。
export function previewSegments(
  text: string,
  ranges: readonly (readonly [number, number])[] = [],
  showSpecial = false,
): PreviewSegment[] {
  const chars = Array.from(text);
  const marked = new Array<boolean>(chars.length).fill(false);
  for (const [rawStart, rawEnd] of ranges) {
    const start = Math.max(0, Math.min(chars.length, Math.trunc(rawStart)));
    const end = Math.max(0, Math.min(chars.length, Math.trunc(rawEnd)));
    for (let i = start; i < end; i++) marked[i] = true;
  }
  let firstVisible = 0;
  while (firstVisible < chars.length && chars[firstVisible] === " ") firstVisible++;
  let lastVisible = chars.length - 1;
  while (lastVisible >= 0 && chars[lastVisible] === " ") lastVisible--;

  const out: PreviewSegment[] = [];
  for (let i = 0; i < chars.length; i++) {
    let ch = chars[i];
    if (showSpecial) {
      if (ch === "\n") ch = "↵";
      else if (ch === "\r") ch = "␍";
      else if (ch === "\t") ch = "⇥";
      else if (ch === " " && (i < firstVisible || i > lastVisible)) ch = "␣";
    }
    const mark = marked[i];
    const last = out[out.length - 1];
    if (last && last.mark === mark) last.text += ch;
    else out.push({ text: ch, mark });
  }
  return out;
}
