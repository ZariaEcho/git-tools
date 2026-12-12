export type ActionView = {
  enabled: boolean;
  reason: string;
};

export type ChangeView = {
  path: string;
  bytes: number;
  large: boolean;
  checkedByDefault: boolean;
};

export type HomeRow = {
  projectId: string;
  name: string;
  sentence: string;
  screen: "project" | "conflict" | "block";
};

export type HomeView = {
  shareRoot: string;
  notice: string;
  projects: HomeRow[];
};

export type ProjectView = {
  projectId: string;
  name: string;
  localPath: string;
  remotePath: string;
  sentence: string;
  emphasis: "" | "pull" | "commit" | "push" | "handover";
  pull: ActionView;
  commit: ActionView;
  push: ActionView;
  handover: ActionView;
  changes: ChangeView[];
  resume: "" | "pull" | "handover";
  resumeSentence: string;
};

export type ConflictItem = {
  relative: string;
  minePreview: string;
  sharePreview: string;
  minePath: string;
  sharePath: string;
  html: boolean;
  usingShare: boolean;
  missingMine: boolean;
  missingShare: boolean;
};

export type ConflictView = {
  projectId: string;
  name: string;
  localPath: string;
  heading: string;
  items: ConflictItem[];
  markerPath: string;
  markerSentence: string;
  openDesign: boolean;
};

export type BlockView = {
  title: string;
  body: string;
  extra: string[];
  action: "open-local" | "scan";
  localPath: string;
  projectId: string;
};

export type FolderView = {
  path: string;
  title: string;
};

export type SuggestionView = {
  localPath: string;
  remotePath: string;
  localTitle: string;
  remoteTitle: string;
  reason: string;
  linked: boolean;
  projectId: string;
};

export type ScanView = {
  shareRoot: string;
  notice: string;
  suggestions: SuggestionView[];
  locals: FolderView[];
  remotes: FolderView[];
};

export type Opened =
  | { screen: "project"; project: ProjectView }
  | { screen: "conflict"; conflict: ConflictView }
  | { screen: "block"; block: BlockView };

export type FlowResult =
  | { kind: "done"; message: string; resume: "" | "pull" | "handover" }
  | { kind: "conflict"; message: string }
  | { kind: "blocked"; message: string };

export type LinkResult =
  | { kind: "linked"; projectId: string }
  | { kind: "blocked"; block: BlockView };

export type HtmlPreview = {
  html: string;
  baseHref: string;
};

export interface DesignSync {
  home(): Promise<HomeView>;
  setShareRoot(path: string): Promise<void>;
  openProject(projectId: string): Promise<Opened>;
  pull(projectId: string): Promise<FlowResult>;
  commit(projectId: string, paths: string[], note: string): Promise<FlowResult>;
  push(projectId: string): Promise<FlowResult>;
  handover(projectId: string): Promise<FlowResult>;
  finishConflict(projectId: string, note: string): Promise<FlowResult>;
  cancelConflict(projectId: string): Promise<FlowResult>;
  useShareVersion(projectId: string, relative: string): Promise<ConflictView>;
  htmlPreview(projectId: string, previewPath: string): Promise<HtmlPreview>;
  block(projectId: string): Promise<BlockView>;
  scan(): Promise<ScanView>;
  addLocalFolder(path: string): Promise<ScanView>;
  linkPair(localPath: string, remotePath: string): Promise<LinkResult>;
  openPath(path: string): Promise<void>;
  launchOpenDesign(): Promise<void>;
  diagnostics(projectId: string): Promise<string>;
  pickFolder(): Promise<string | null>;
}
