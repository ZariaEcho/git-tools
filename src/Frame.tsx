import type { ReactNode } from "react";
import { backLabel, copyLabel } from "./copy";

export function Frame(props: {
  onBack?: () => void;
  onCopy: () => void;
  children: ReactNode;
}) {
  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">设计同步</div>
        <div className="top-actions">
          {props.onBack ? (
            <button type="button" className="ghost" onClick={props.onBack}>
              {backLabel}
            </button>
          ) : null}
          <button type="button" className="ghost" onClick={props.onCopy}>
            {copyLabel}
          </button>
        </div>
      </header>
      <main>{props.children}</main>
    </div>
  );
}
