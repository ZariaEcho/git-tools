import type { ProjectView } from "../api";
import { largeFile, largeHint, noteLabel } from "../copy";
import { formatBytes } from "../format";
import { Frame } from "../Frame";

export function ProjectScreen(props: {
  view: ProjectView;
  note: string;
  checked: Record<string, boolean>;
  banner: string;
  busy: boolean;
  onNote: (value: string) => void;
  onToggle: (path: string, value: boolean) => void;
  onPull: () => void;
  onCommit: () => void;
  onPush: () => void;
  onHandover: () => void;
  onBack: () => void;
  onCopy: () => void;
}) {
  const chosen = props.view.changes.filter((file) => props.checked[file.path]);
  const commitEnabled = props.view.commit.enabled && chosen.length > 0 && !props.busy;
  const commitReason = !props.view.commit.enabled
    ? props.view.commit.reason
    : chosen.length === 0
      ? props.view.commit.reason || "没有要提交的修改"
      : "";
  return (
    <Frame onBack={props.onBack} onCopy={props.onCopy}>
      {props.banner ? <p className="banner">{props.banner}</p> : null}
      <h1>{props.view.name}</h1>
      <p className="status">{props.view.sentence}</p>
      {props.view.resumeSentence ? <p className="notice">{props.view.resumeSentence}</p> : null}
      <p className="path">
        <span>本机路径</span>
        {props.view.localPath}
      </p>
      <p className="path">
        <span>共享路径</span>
        {props.view.remotePath}
      </p>
      <div className="actions">
        <Action
          label="拉取"
          emphasis={props.view.emphasis === "pull"}
          enabled={props.view.pull.enabled && !props.busy}
          reason={props.view.pull.reason}
          onClick={props.onPull}
        />
        <Action
          label="提交"
          emphasis={props.view.emphasis === "commit"}
          enabled={commitEnabled}
          reason={commitReason}
          onClick={props.onCommit}
        />
        <Action
          label="推送到我的分支"
          emphasis={props.view.emphasis === "push"}
          enabled={props.view.push.enabled && !props.busy}
          reason={props.view.push.reason}
          onClick={props.onPush}
        />
        <Action
          label="交给大家"
          emphasis={props.view.emphasis === "handover"}
          enabled={props.view.handover.enabled && !props.busy}
          reason={props.view.handover.reason}
          onClick={props.onHandover}
        />
      </div>
      <ul className="files">
        {props.view.changes.map((file) => (
          <li key={file.path} className={file.large ? "file large" : "file"}>
            <label>
              <input
                type="checkbox"
                checked={Boolean(props.checked[file.path])}
                onChange={(event) => props.onToggle(file.path, event.target.checked)}
              />
              <span>{file.path}</span>
              <span className="size">{formatBytes(file.bytes)}</span>
            </label>
            {file.large ? (
              <>
                <p className="hint">{largeFile}</p>
                <p className="hint">{largeHint}</p>
              </>
            ) : null}
          </li>
        ))}
      </ul>
      <label className="note">
        {noteLabel}
        <input value={props.note} onChange={(event) => props.onNote(event.target.value)} />
      </label>
    </Frame>
  );
}

function Action(props: {
  label: string;
  emphasis: boolean;
  enabled: boolean;
  reason: string;
  onClick: () => void;
}) {
  const reasonId = props.reason ? `${props.label}-reason` : undefined;
  return (
    <div className="action">
      <button
        type="button"
        className={props.emphasis ? "solid" : "line"}
        disabled={!props.enabled}
        aria-describedby={reasonId}
        onClick={props.onClick}
      >
        {props.label}
      </button>
      {props.reason ? (
        <p id={reasonId} className="reason">
          {props.reason}
        </p>
      ) : (
        <p className="reason" />
      )}
    </div>
  );
}
