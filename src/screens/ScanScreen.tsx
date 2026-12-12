import type { ScanView } from "../api";
import { pickBoth } from "../copy";
import { Frame } from "../Frame";

export function ScanScreen(props: {
  view: ScanView;
  folder: string;
  localPick: string;
  remotePick: string;
  banner: string;
  busy: boolean;
  onFolder: (value: string) => void;
  onAdd: () => void;
  onLocalPick: (path: string) => void;
  onRemotePick: (path: string) => void;
  onLink: (localPath: string, remotePath: string) => void;
  onContinue: (projectId: string) => void;
  onBack: () => void;
  onCopy: () => void;
}) {
  const canPair = Boolean(props.localPick && props.remotePick) && !props.busy;
  return (
    <Frame onBack={props.onBack} onCopy={props.onCopy}>
      {props.banner ? <p className="banner">{props.banner}</p> : null}
      {props.view.notice ? <p className="notice">{props.view.notice}</p> : null}
      {props.view.shareRoot ? (
        <p className="path">
          <span>共享根目录</span>
          {props.view.shareRoot}
        </p>
      ) : null}
      <section className="panel">
        <h2>建议</h2>
        {props.view.suggestions.length === 0 ? <p className="quiet">还没有建议。</p> : null}
        {props.view.suggestions.map((item) => (
          <article key={`${item.localPath}|${item.remotePath}`} className="pair" aria-label={item.localTitle}>
            <p className="tag">{item.reason}</p>
            <p>
              <span>本机</span>
              {item.localTitle}
            </p>
            <p className="path">{item.localPath}</p>
            <p>
              <span>共享</span>
              {item.remoteTitle}
            </p>
            <p className="path">{item.remotePath}</p>
            {item.linked ? (
              <button type="button" className="solid" onClick={() => props.onContinue(item.projectId)}>
                继续
              </button>
            ) : (
              <button
                type="button"
                className="solid"
                disabled={props.busy}
                onClick={() => props.onLink(item.localPath, item.remotePath)}
              >
                接上
              </button>
            )}
          </article>
        ))}
      </section>
      <section className="panel" aria-label="还没对上">
        <h2>还没对上</h2>
        <div className="columns">
          <div>
            <h3>本机工作区</h3>
            {props.view.locals.map((item) => (
              <label key={item.path} className="choice">
                <input
                  type="radio"
                  name="local-unmatched"
                  checked={props.localPick === item.path}
                  onChange={() => props.onLocalPick(item.path)}
                />
                <span>
                  <strong>{item.title}</strong>
                  {item.path}
                </span>
              </label>
            ))}
          </div>
          <div>
            <h3>共享文件夹</h3>
            {props.view.remotes.map((item) => (
              <label key={item.path} className="choice">
                <input
                  type="radio"
                  name="remote-unmatched"
                  checked={props.remotePick === item.path}
                  onChange={() => props.onRemotePick(item.path)}
                />
                <span>
                  <strong>{item.title}</strong>
                  {item.path}
                </span>
              </label>
            ))}
          </div>
        </div>
        <button
          type="button"
          className="solid"
          disabled={!canPair}
          onClick={() => props.onLink(props.localPick, props.remotePick)}
        >
          接上
        </button>
        {canPair ? null : <p className="reason">{pickBoth}</p>}
      </section>
      <form
        className="panel"
        onSubmit={(event) => {
          event.preventDefault();
          props.onAdd();
        }}
      >
        <label>
          本机文件夹
          <input
            value={props.folder}
            onChange={(event) => props.onFolder(event.target.value)}
            spellCheck={false}
          />
        </label>
        <button type="submit" className="line">
          添加本机文件夹
        </button>
      </form>
    </Frame>
  );
}
