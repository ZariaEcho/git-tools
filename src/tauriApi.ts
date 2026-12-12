import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  BlockView,
  ConflictView,
  DesignSync,
  FlowResult,
  HomeView,
  HtmlPreview,
  LinkResult,
  Opened,
  ScanView,
} from "./api";

type RawHtml = {
  html: string;
  directory: string;
};

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const tauriApi: DesignSync = {
  home: () => call<HomeView>("home"),
  setShareRoot: (path) => call<void>("set_share_root", { path }),
  openProject: (projectId) => call<Opened>("open_project", { projectId }),
  pull: (projectId) => call<FlowResult>("pull", { projectId }),
  commit: (projectId, paths, note) => call<FlowResult>("commit", { projectId, paths, note }),
  push: (projectId) => call<FlowResult>("push_branch", { projectId }),
  handover: (projectId) => call<FlowResult>("handover", { projectId }),
  finishConflict: (projectId, note) => call<FlowResult>("finish_conflict", { projectId, note }),
  cancelConflict: (projectId) => call<FlowResult>("cancel_conflict", { projectId }),
  useShareVersion: (projectId, relative) =>
    call<ConflictView>("use_share_version", { projectId, relative }),
  htmlPreview: async (projectId, previewPath) => {
    const raw = await call<RawHtml>("html_preview", { projectId, previewPath });
    const base = convertFileSrc(raw.directory);
    const preview: HtmlPreview = {
      html: raw.html,
      baseHref: base.endsWith("/") ? base : `${base}/`,
    };
    return preview;
  },
  block: (projectId) => call<BlockView>("block", { projectId }),
  scan: () => call<ScanView>("scan"),
  addLocalFolder: (path) => call<ScanView>("add_local_folder", { path }),
  linkPair: (localPath, remotePath) => call<LinkResult>("link_pair", { localPath, remotePath }),
  openPath: (path) => call<void>("open_path", { path }),
  launchOpenDesign: () => call<void>("launch_opendesign"),
  diagnostics: (projectId) => call<string>("diagnostics", { projectId }),
  pickFolder: async () => {
    const picked = await open({ directory: true, multiple: false, title: "添加本机文件夹" });
    if (typeof picked === "string") {
      return picked;
    }
    return null;
  },
};
