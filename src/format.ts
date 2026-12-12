export function formatBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${trimNumber(bytes / (1024 * 1024))} MB`;
  }
  if (bytes >= 1024) {
    return `${trimNumber(bytes / 1024)} KB`;
  }
  return `${bytes} B`;
}

function trimNumber(value: number): string {
  const text = value.toFixed(1);
  return text.endsWith(".0") ? text.slice(0, -2) : text;
}

export function withBase(html: string, baseHref: string): string {
  const tag = `<base href="${escapeAttr(baseHref)}">`;
  const match = /<head[^>]*>/i.exec(html);
  if (!match) {
    return `${tag}${html}`;
  }
  const at = match.index + match[0].length;
  return `${html.slice(0, at)}${tag}${html.slice(at)}`;
}

function escapeAttr(value: string): string {
  return value.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;");
}

export function textOf(err: unknown): string {
  if (typeof err === "string" && err.trim()) {
    return err;
  }
  if (err instanceof Error && err.message.trim()) {
    return err.message;
  }
  return "这次没有做成，共享文件夹保持原样。";
}
