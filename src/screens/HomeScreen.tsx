import type { HomeView } from "../api";
import { nothingLinked } from "../copy";
import { Frame } from "../Frame";

export function HomeScreen(props: {
  view: HomeView;
  selected: string;
  shareOpen: boolean;
  draft: string;
  banner: string;
  onSelect: (id: string) => void;
  onOpen: () => void;
  onScan: () => void;
  onToggleShare: () => void;
  onDraft: (value: string) => void;
  onSaveShare: () => void;
  onCopy: () => void;
}) {
  return (
    <Frame onCopy={props.onCopy}>
      {props.banner ? <p className="banner">{props.banner}</p> : null}
      {props.view.notice ? <p className="notice">{props.view.notice}</p> : null}
      {props.view.shareRoot ? (
        <p className="path">
          <span>共享根目录</span>
          {props.view.shareRoot}
        </p>
      ) : null}
      <div className="rows">
        {props.view.projects.map((row) => (
          <button
            key={row.projectId}
            type="button"
            className={props.selected === row.projectId ? "row selected" : "row"}
            aria-pressed={props.selected === row.projectId}
            onClick={() => props.onSelect(row.projectId)}
          >
            <span className="name">{row.name}</span>
            <span>{row.sentence}</span>
          </button>
        ))}
      </div>
      {props.view.projects.length === 0 ? <p className="notice">{nothingLinked}</p> : null}
      <div className="toolbar">
        <button type="button" className="solid" disabled={!props.selected} onClick={props.onOpen}>
          打开项目
        </button>
        <button type="button" className="line" onClick={props.onScan}>
          扫描旧项目
        </button>
        <button type="button" className="line" onClick={props.onToggleShare}>
          设置共享根目录
        </button>
      </div>
      {props.shareOpen ? (
        <form
          className="panel"
          onSubmit={(event) => {
            event.preventDefault();
            props.onSaveShare();
          }}
        >
          <label>
            共享根目录
            <input
              value={props.draft}
              onChange={(event) => props.onDraft(event.target.value)}
              placeholder={"\\\\nas\\设计"}
              spellCheck={false}
            />
          </label>
          <button type="submit" className="solid">
            保存
          </button>
        </form>
      ) : null}
    </Frame>
  );
}
