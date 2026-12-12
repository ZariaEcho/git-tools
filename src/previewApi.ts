import type {
  BlockView,
  ConflictView,
  DesignSync,
  HomeView,
  ProjectView,
  ScanView,
} from "./api";

const block: BlockView = {
  title: "这是共享磁盘上的项目，不能在这里改。",
  body: "请回到自己电脑上的 OpenDesign 工作区。",
  extra: ["共享文件夹里有直接修改，不能交给大家", "程序不会覆盖或收走那些修改。"],
  action: "open-local",
  localPath: "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\brand",
  projectId: "share",
};

const conflict: ConflictView = {
  projectId: "clash",
  name: "海报",
  localPath: "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\poster",
  heading: "有文件需要在 OpenDesign 里改完再提交",
  markerPath: "",
  markerSentence: "",
  openDesign: true,
  items: [
    {
      relative: "index.html",
      minePreview: ".od-git-preview/index.html.我的版本.html",
      sharePreview: ".od-git-preview/index.html.共享版本.html",
      minePath: "C:\\preview\\index.html.我的版本.html",
      sharePath: "C:\\preview\\index.html.共享版本.html",
      html: true,
      usingShare: false,
      missingMine: false,
      missingShare: false,
    },
    {
      relative: "logo.png",
      minePreview: ".od-git-preview/logo.png.我的版本.png",
      sharePreview: ".od-git-preview/logo.png.共享版本.png",
      minePath: "C:\\preview\\logo.png.我的版本.png",
      sharePath: "C:\\preview\\logo.png.共享版本.png",
      html: false,
      usingShare: false,
      missingMine: false,
      missingShare: false,
    },
  ],
};

function project(id: string, sentence: string, emphasis: ProjectView["emphasis"]): ProjectView {
  const dirty = sentence === "有还没提交的修改";
  return {
    projectId: id,
    name: id === "ready" ? "手册" : "品牌站",
    localPath: "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\brand",
    remotePath: "\\\\nas\\设计\\品牌站",
    sentence,
    emphasis,
    pull: dirty
      ? { enabled: false, reason: "先提交再拉取" }
      : { enabled: true, reason: "" },
    commit: dirty
      ? { enabled: true, reason: "" }
      : { enabled: false, reason: "没有要提交的修改" },
    push: { enabled: true, reason: "" },
    handover: dirty
      ? { enabled: false, reason: "先提交再交给大家" }
      : { enabled: true, reason: "" },
    changes: dirty
      ? [
          { path: "index.html", bytes: 2048, large: false, checkedByDefault: true },
          { path: "video.mp4", bytes: 52 * 1024 * 1024, large: true, checkedByDefault: false },
        ]
      : [],
    resume: "",
    resumeSentence: "",
  };
}

export function createPreviewApi(): DesignSync {
  let home: HomeView = {
    shareRoot: "\\\\nas\\设计",
    notice: "",
    projects: [
      { projectId: "ready", name: "手册", sentence: "可以开始", screen: "project" },
      { projectId: "dirty", name: "品牌站", sentence: "有还没提交的修改", screen: "project" },
      { projectId: "pushed", name: "画册", sentence: "已提交，还没推送到你的分支", screen: "project" },
      { projectId: "shared", name: "封面", sentence: "已推送，还没交给大家", screen: "project" },
      { projectId: "newer", name: "目录", sentence: "共享文件夹有新版本，请先拉取", screen: "project" },
      { projectId: "share", name: "共享上的品牌站", sentence: "这是共享磁盘上的项目，不能在这里改", screen: "block" },
      { projectId: "clash", name: "海报", sentence: "有还没提交的修改", screen: "conflict" },
    ],
  };
  const scan: ScanView = {
    shareRoot: "\\\\nas\\设计",
    notice: "",
    suggestions: [
      {
        localPath: "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\draft",
        remotePath: "\\\\nas\\设计\\草稿",
        localTitle: "草稿",
        remoteTitle: "草稿",
        reason: "标题相同",
        linked: false,
        projectId: "",
      },
      {
        localPath: "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\brand",
        remotePath: "\\\\nas\\设计\\品牌站",
        localTitle: "品牌站",
        remoteTitle: "品牌站",
        reason: "已经衔接过",
        linked: true,
        projectId: "dirty",
      },
    ],
    locals: [{ path: "C:\\designs\\另一个", title: "另一个" }],
    remotes: [{ path: "\\\\nas\\设计\\另一个", title: "另一个" }],
  };
  return {
    home: async () => home,
    setShareRoot: async (path) => {
      home = { ...home, shareRoot: path, notice: "" };
    },
    openProject: async (projectId) => {
      const row = home.projects.find((item) => item.projectId === projectId);
      if (row?.screen === "block") {
        return { screen: "block", block };
      }
      if (row?.screen === "conflict" || projectId === "clash") {
        return { screen: "conflict", conflict };
      }
      const sentence = row?.sentence ?? "可以开始";
      const emphasis =
        sentence === "有还没提交的修改"
          ? "commit"
          : sentence === "已提交，还没推送到你的分支"
            ? "push"
            : sentence === "已推送，还没交给大家"
              ? "handover"
              : sentence === "共享文件夹有新版本，请先拉取"
                ? "pull"
                : "";
      return { screen: "project", project: project(projectId, sentence, emphasis) };
    },
    pull: async () => ({ kind: "done", message: "已经是最新", resume: "" }),
    commit: async () => ({ kind: "done", message: "已经提交", resume: "" }),
    push: async () => ({ kind: "done", message: "已经推送到你的分支", resume: "" }),
    handover: async () => ({ kind: "blocked", message: "共享文件夹里有直接修改，不能交给大家" }),
    finishConflict: async () => ({
      kind: "done",
      message: "改完的文件已经提交，可以再次拉取。",
      resume: "pull",
    }),
    cancelConflict: async () => ({ kind: "done", message: "这次合并已经取消", resume: "" }),
    useShareVersion: async () => ({
      ...conflict,
      items: conflict.items.map((item) =>
        item.relative === "index.html" ? { ...item, usingShare: true } : item,
      ),
    }),
    htmlPreview: async (_projectId, previewPath) => ({
      html: previewPath.includes("共享")
        ? "<html><head><title>共享</title></head><body><p>共享版本</p></body></html>"
        : "<html><head><title>我的</title></head><body><p>我的版本</p></body></html>",
      baseHref: "https://asset.localhost/C:/projects/poster/",
    }),
    block: async () => block,
    scan: async () => scan,
    addLocalFolder: async (path) => ({
      ...scan,
      locals: [...scan.locals, { path, title: path }],
    }),
    linkPair: async () => ({ kind: "linked", projectId: "dirty" }),
    openPath: async () => undefined,
    launchOpenDesign: async () => undefined,
    diagnostics: async () =>
      "程序版本: 0.1.0\nWindows 用户名: ZhangSan\n分支: users/zhangsan\n本机路径: C:\\projects\\brand\n共享路径: \\\\nas\\设计\\品牌站\n主分支名: main\n最近一次 Git 命令:\n退出码:\n标准错误:",
    pickFolder: async () => "C:\\Users\\张三\\AppData\\Roaming\\Open Design\\namespaces\\release-stable-win\\data\\projects\\extra",
  };
}
