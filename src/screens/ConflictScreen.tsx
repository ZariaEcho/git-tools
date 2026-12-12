import type { ConflictView } from "../api";
import {
  mineLabel,
  missingMine,
  missingShare,
  noteLabel,
  previewing,
  shareLabel,
  workspaceMine,
  workspaceShare,
} from "../copy";
import { withBase } from "../format";
import { Frame } from "../Frame";

export type PreviewState = { html: string; baseHref: string } | { error: string };

export function ConflictScreen(props: {
  view: ConflictView;
  note: string;
  previews: Record<string, PreviewState | undefined>;
  banner: string;
  busy: boolean;
  onNote: (value: string) => void;
  onUseShare: (relative: string) => void;
  onOpenFile: (path: string) => void;
  onOpenWorkspace: () => void;
  onOpenDesign: () => void;
  onFinish: () => void;
  onCancel: () => void;
  onBack: () => void;
  onCopy: () => void;
}) {
  const blocked = Boolean(props.view.markerSentence) || props.busy;
  return (
    <Frame onBack={props.onBack} onCopy={props.onCopy}>
      {props.banner ? <p className="banner">{props.banner}</p> : null}
      <h1>{props.view.name}</h1>
      <p className="status">{props.view.heading}</p>
      {props.view.items.map((item) => (
        <section key={item.relative} className="panel" aria-label={item.relative}>
          <h2>{item.relative}</h2>
          <p className="notice">{item.usingShare ? workspaceShare : workspaceMine}</p>
          <div className="previews">
            <PreviewSide
              label={mineLabel}
              html={item.html}
              missing={item.missingMine}
              missingText={missingMine}
              path={item.minePath}
              preview={props.previews[item.minePreview]}
              onOpenFile={() => props.onOpenFile(item.minePath)}
            />
            <PreviewSide
              label={shareLabel}
              html={item.html}
              missing={item.missingShare}
              missingText={missingShare}
              path={item.sharePath}
              preview={props.previews[item.sharePreview]}
              onOpenFile={() => props.onOpenFile(item.sharePath)}
            />
          </div>
          <button type="button" className="line" disabled={props.busy} onClick={() => props.onUseShare(item.relative)}>
            这个文件用共享版本
          </button>
        </section>
      ))}
      <div className="toolbar">
        <button type="button" className="line" onClick={props.onOpenWorkspace}>
          在资源管理器中打开工作区
        </button>
        {props.view.openDesign ? (
          <button type="button" className="line" onClick={props.onOpenDesign}>
            打开 OpenDesign
          </button>
        ) : null}
      </div>
      <label className="note">
        {noteLabel}
        <input value={props.note} onChange={(event) => props.onNote(event.target.value)} />
      </label>
      <div className="toolbar">
        <button type="button" className="solid" disabled={blocked} onClick={props.onFinish}>
          提交
        </button>
        <button type="button" className="line" disabled={props.busy} onClick={props.onCancel}>
          取消这次合并
        </button>
      </div>
      {props.view.markerSentence ? <p className="reason">{props.view.markerSentence}</p> : null}
    </Frame>
  );
}

function PreviewSide(props: {
  label: string;
  html: boolean;
  missing: boolean;
  missingText: string;
  path: string;
  preview: PreviewState | undefined;
  onOpenFile: () => void;
}) {
  return (
    <div className="side">
      <h3>{props.label}</h3>
      {props.missing ? <p>{props.missingText}</p> : null}
      {props.html && !props.missing ? <HtmlFrame label={props.label} preview={props.preview} /> : null}
      {!props.html && !props.missing ? (
        <button type="button" className="line" onClick={props.onOpenFile}>
          打开文件
        </button>
      ) : null}
    </div>
  );
}

function HtmlFrame(props: { label: string; preview: PreviewState | undefined }) {
  if (!props.preview) {
    return <p className="quiet">{previewing}</p>;
  }
  if ("error" in props.preview) {
    return <p className="reason">{props.preview.error}</p>;
  }
  return (
    <iframe
      title={props.label}
      sandbox="allow-scripts allow-same-origin"
      srcDoc={withBase(props.preview.html, props.preview.baseHref)}
    />
  );
}
