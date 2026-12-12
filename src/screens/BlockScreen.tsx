import type { BlockView } from "../api";
import { Frame } from "../Frame";

export function BlockScreen(props: {
  view: BlockView;
  banner: string;
  onOpenLocal: () => void;
  onScan: () => void;
  onBack: () => void;
  onCopy: () => void;
}) {
  return (
    <Frame onBack={props.onBack} onCopy={props.onCopy}>
      {props.banner ? <p className="banner">{props.banner}</p> : null}
      <h1>{props.view.title}</h1>
      <p className="status">{props.view.body}</p>
      {props.view.extra.map((line) => (
        <p key={line} className="notice">
          {line}
        </p>
      ))}
      <div className="toolbar">
        {props.view.action === "open-local" ? (
          <button type="button" className="solid" onClick={props.onOpenLocal}>
            打开本机工作区
          </button>
        ) : (
          <button type="button" className="solid" onClick={props.onScan}>
            去扫描衔接
          </button>
        )}
      </div>
    </Frame>
  );
}
