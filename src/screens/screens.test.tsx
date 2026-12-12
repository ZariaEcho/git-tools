import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  BlockView,
  ConflictView,
  DesignSync,
  HomeView,
  ProjectView,
  ScanView,
} from "../api";
import { App } from "../App";
import { largeFile, largeHint, workspaceMine, workspaceShare } from "../copy";
import { formatBytes, withBase } from "../format";
import { BlockScreen } from "./BlockScreen";
import { ConflictScreen } from "./ConflictScreen";
import { HomeScreen } from "./HomeScreen";
import { ProjectScreen } from "./ProjectScreen";
import { ScanScreen } from "./ScanScreen";

afterEach(() => {
  cleanup();
});

const banned = ["commit", "merge", "rebase", "detached"];

function assertPlain(node: HTMLElement) {
  const text = node.textContent?.toLowerCase() ?? "";
  for (const word of banned) {
    expect(text.includes(word)).toBe(false);
  }
}

function homeView(): HomeView {
  return {
    shareRoot: "\\\\nas\\设计",
    notice: "",
    projects: [
      { projectId: "ready", name: "手册", sentence: "可以开始", screen: "project" },
      { projectId: "dirty", name: "品牌站", sentence: "有还没提交的修改", screen: "project" },
      { projectId: "unpushed", name: "画册", sentence: "已提交，还没推送到你的分支", screen: "project" },
      { projectId: "handed", name: "封面", sentence: "已推送，还没交给大家", screen: "project" },
      { projectId: "newer", name: "目录", sentence: "共享文件夹有新版本，请先拉取", screen: "project" },
      { projectId: "share", name: "共享盘", sentence: "这是共享磁盘上的项目，不能在这里改", screen: "block" },
    ],
  };
}

function dirtyProject(): ProjectView {
  return {
    projectId: "dirty",
    name: "品牌站",
    localPath: "C:\\projects\\brand",
    remotePath: "\\\\nas\\设计\\品牌站",
    sentence: "有还没提交的修改",
    emphasis: "commit",
    pull: { enabled: false, reason: "先提交再拉取" },
    commit: { enabled: true, reason: "" },
    push: { enabled: true, reason: "" },
    handover: { enabled: false, reason: "先提交再交给大家" },
    changes: [
      { path: "index.html", bytes: 2048, large: false, checkedByDefault: true },
      { path: "video.mp4", bytes: 52 * 1024 * 1024, large: true, checkedByDefault: false },
    ],
    resume: "",
    resumeSentence: "",
  };
}

function scanView(): ScanView {
  return {
    shareRoot: "\\\\nas\\设计",
    notice: "没有自动找到 OpenDesign 工作区，可以用「添加本机文件夹」选一个目录。",
    suggestions: [
      {
        localPath: "C:\\draft",
        remotePath: "\\\\nas\\设计\\草稿",
        localTitle: "草稿",
        remoteTitle: "草稿",
        reason: "标题相同",
        linked: false,
        projectId: "",
      },
      {
        localPath: "C:\\brand",
        remotePath: "\\\\nas\\设计\\品牌站",
        localTitle: "品牌站",
        remoteTitle: "品牌站",
        reason: "已经衔接过",
        linked: true,
        projectId: "dirty",
      },
    ],
    locals: [{ path: "C:\\other", title: "另一个" }],
    remotes: [{ path: "\\\\nas\\设计\\另一个", title: "另一个共享" }],
  };
}

function conflictView(marker: string): ConflictView {
  return {
    projectId: "clash",
    name: "海报",
    localPath: "C:\\projects\\poster",
    heading: "有文件需要在 OpenDesign 里改完再提交",
    markerPath: marker ? "index.html" : "",
    markerSentence: marker,
    openDesign: true,
    items: [
      {
        relative: "index.html",
        minePreview: ".od-git-preview/index.html.我的版本.html",
        sharePreview: ".od-git-preview/index.html.共享版本.html",
        minePath: "C:\\preview\\mine.html",
        sharePath: "C:\\preview\\share.html",
        html: true,
        usingShare: false,
        missingMine: false,
        missingShare: false,
      },
      {
        relative: "logo.png",
        minePreview: ".od-git-preview/logo.png.我的版本.png",
        sharePreview: ".od-git-preview/logo.png.共享版本.png",
        minePath: "C:\\preview\\mine.png",
        sharePath: "C:\\preview\\share.png",
        html: false,
        usingShare: false,
        missingMine: false,
        missingShare: false,
      },
    ],
  };
}

const htmlPreviews = {
  ".od-git-preview/index.html.我的版本.html": {
    html: "<html><head><title>我的</title></head><body><p>mine-body</p></body></html>",
    baseHref: "https://asset.localhost/poster/",
  },
  ".od-git-preview/index.html.共享版本.html": {
    html: "<html><head><title>共享</title></head><body><p>share-body</p></body></html>",
    baseHref: "https://asset.localhost/poster/",
  },
};

describe("五个界面", () => {
  it("首页用规定的句子，并提供三个入口", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    const onScan = vi.fn();
    const onSave = vi.fn();
    const view = homeView();
    function Harness() {
      const [selected, setSelected] = useState("");
      const [open, setOpen] = useState(false);
      return (
        <HomeScreen
          view={view}
          selected={selected}
          shareOpen={open}
          draft="\\\\nas\\设计"
          banner=""
          onSelect={setSelected}
          onOpen={onOpen}
          onScan={onScan}
          onToggleShare={() => setOpen(true)}
          onDraft={() => undefined}
          onSaveShare={onSave}
          onCopy={() => undefined}
        />
      );
    }
    render(<Harness />);
    for (const sentence of view.projects.map((row) => row.sentence)) {
      expect(screen.getByText(sentence)).toBeTruthy();
    }
    expect((screen.getByRole("button", { name: "打开项目" }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: /品牌站/ }));
    await user.click(screen.getByRole("button", { name: "打开项目" }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "扫描旧项目" }));
    expect(onScan).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "设置共享根目录" }));
    await user.click(screen.getByRole("button", { name: "保存" }));
    expect(onSave).toHaveBeenCalledTimes(1);
    assertPlain(document.body);
  });

  it("项目页在不能拉取时说明原因，大文件默认不选", async () => {
    const user = userEvent.setup();
    const onCommit = vi.fn();
    function Harness() {
      const view = dirtyProject();
      const [checked, setChecked] = useState<Record<string, boolean>>({
        "index.html": true,
        "video.mp4": false,
      });
      const [note, setNote] = useState("");
      return (
        <ProjectScreen
          view={view}
          note={note}
          checked={checked}
          banner=""
          busy={false}
          onNote={setNote}
          onToggle={(path, value) => setChecked({ ...checked, [path]: value })}
          onPull={() => undefined}
          onCommit={onCommit}
          onPush={() => undefined}
          onHandover={() => undefined}
          onBack={() => undefined}
          onCopy={() => undefined}
        />
      );
    }
    render(<Harness />);
    expect(screen.getByText("有还没提交的修改")).toBeTruthy();
    expect(screen.getByText("本机路径").parentElement?.textContent).toContain("C:\\projects\\brand");
    expect(screen.getByText("共享路径").parentElement?.textContent).toContain("\\\\nas\\设计\\品牌站");
    expect((screen.getByRole("button", { name: "拉取" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("先提交再拉取")).toBeTruthy();
    expect((screen.getByRole("button", { name: "交给大家" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("先提交再交给大家")).toBeTruthy();
    const video = screen.getByRole("checkbox", { name: /video\.mp4/ }) as HTMLInputElement;
    expect(video.checked).toBe(false);
    expect(screen.getByText(largeFile)).toBeTruthy();
    expect(screen.getByText(largeHint)).toBeTruthy();
    expect(screen.getByText(formatBytes(52 * 1024 * 1024))).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "提交" }));
    expect(onCommit).toHaveBeenCalledTimes(1);
    assertPlain(document.body);
  });

  it("扫描页在点接上之前不衔接，已经衔接的进入项目", async () => {
    const user = userEvent.setup();
    const onLink = vi.fn();
    const onContinue = vi.fn();
    const onAdd = vi.fn();
    function Harness() {
      const [folder, setFolder] = useState("");
      const [localPick, setLocalPick] = useState("");
      const [remotePick, setRemotePick] = useState("");
      return (
        <ScanScreen
          view={scanView()}
          folder={folder}
          localPick={localPick}
          remotePick={remotePick}
          banner=""
          busy={false}
          onFolder={setFolder}
          onAdd={onAdd}
          onLocalPick={setLocalPick}
          onRemotePick={setRemotePick}
          onLink={onLink}
          onContinue={onContinue}
          onBack={() => undefined}
          onCopy={() => undefined}
        />
      );
    }
    render(<Harness />);
    expect(onLink).not.toHaveBeenCalled();
    expect(screen.getByText("标题相同")).toBeTruthy();
    expect(screen.getByText("已经衔接过")).toBeTruthy();
    const radios = screen.getAllByRole("radio") as HTMLInputElement[];
    expect(radios.every((radio) => !radio.checked)).toBe(true);
    const manual = screen.getAllByRole("button", { name: "接上" }).find((button) => button.hasAttribute("disabled"));
    expect(manual).toBeTruthy();
    await user.click(within(screen.getByRole("article", { name: "草稿" })).getByRole("button", { name: "接上" }));
    expect(onLink).toHaveBeenCalledWith("C:\\draft", "\\\\nas\\设计\\草稿");
    await user.click(within(screen.getByRole("article", { name: "品牌站" })).getByRole("button", { name: "继续" }));
    expect(onContinue).toHaveBeenCalledWith("dirty");
    expect(onLink).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("radio", { name: /另一个共享/ }));
    await user.click(screen.getByRole("radio", { name: /C:\\other/ }));
    const unmatched = within(screen.getByRole("region", { name: "还没对上" })).getByRole("button", { name: "接上" });
    expect((unmatched as HTMLButtonElement).disabled).toBe(false);
    await user.click(unmatched);
    expect(onLink).toHaveBeenLastCalledWith("C:\\other", "\\\\nas\\设计\\另一个");
    await user.type(screen.getByRole("textbox", { name: "本机文件夹" }), "C:\\added");
    await user.click(screen.getByRole("button", { name: "添加本机文件夹" }));
    expect(onAdd).toHaveBeenCalledTimes(1);
    assertPlain(document.body);
  });

  it("冲突页内嵌预览网页，其他文件只打开", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    const onUse = vi.fn();
    const onFinish = vi.fn();
    const onWorkspace = vi.fn();
    const onDesign = vi.fn();
    const { rerender } = render(
      <ConflictScreen
        view={conflictView("这个文件里还有冲突标记：index.html")}
        note=""
        previews={htmlPreviews}
        banner=""
        busy={false}
        onNote={() => undefined}
        onUseShare={onUse}
        onOpenFile={onOpen}
        onOpenWorkspace={onWorkspace}
        onOpenDesign={onDesign}
        onFinish={onFinish}
        onCancel={() => undefined}
        onBack={() => undefined}
        onCopy={() => undefined}
      />,
    );
    expect(screen.getAllByText(workspaceMine).length).toBeGreaterThan(0);
    const page = screen.getByRole("region", { name: "index.html" });
    const frames = page.querySelectorAll("iframe");
    expect(frames).toHaveLength(2);
    expect(frames[0]?.getAttribute("srcdoc")).toContain("mine-body");
    expect(frames[0]?.getAttribute("srcdoc")).toContain("<base href=");
    expect(frames[1]?.getAttribute("srcdoc")).toContain("share-body");
    const logo = screen.getByRole("region", { name: "logo.png" });
    expect(logo.querySelector("iframe")).toBeNull();
    await user.click(within(logo).getAllByRole("button", { name: "打开文件" })[0] as HTMLButtonElement);
    expect(onOpen).toHaveBeenCalledWith("C:\\preview\\mine.png");
    expect((screen.getByRole("button", { name: "提交" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("这个文件里还有冲突标记：index.html")).toBeTruthy();
    await user.click(within(page).getByRole("button", { name: "这个文件用共享版本" }));
    expect(onUse).toHaveBeenCalledWith("index.html");
    await user.click(screen.getByRole("button", { name: "在资源管理器中打开工作区" }));
    expect(onWorkspace).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "打开 OpenDesign" }));
    expect(onDesign).toHaveBeenCalledTimes(1);
    rerender(
      <ConflictScreen
        view={{
          ...conflictView(""),
          items: conflictView("").items.map((item) =>
            item.relative === "index.html" ? { ...item, usingShare: true } : item,
          ),
        }}
        note=""
        previews={htmlPreviews}
        banner=""
        busy={false}
        onNote={() => undefined}
        onUseShare={onUse}
        onOpenFile={onOpen}
        onOpenWorkspace={onWorkspace}
        onOpenDesign={() => undefined}
        onFinish={onFinish}
        onCancel={() => undefined}
        onBack={() => undefined}
        onCopy={() => undefined}
      />,
    );
    expect(screen.getAllByText(workspaceShare).length).toBeGreaterThan(0);
    expect((screen.getByRole("button", { name: "提交" }) as HTMLButtonElement).disabled).toBe(false);
    await user.click(screen.getByRole("button", { name: "提交" }));
    expect(onFinish).toHaveBeenCalledTimes(1);
    assertPlain(document.body);
  });

  it("拦住页写出不能在共享磁盘上改，并指回本机或去扫描", async () => {
    const user = userEvent.setup();
    const onOpen = vi.fn();
    const onScan = vi.fn();
    const paired: BlockView = {
      title: "这是共享磁盘上的项目，不能在这里改。",
      body: "请回到自己电脑上的 OpenDesign 工作区。",
      extra: ["共享文件夹里有直接修改，不能交给大家", "程序不会覆盖或收走那些修改。"],
      action: "open-local",
      localPath: "C:\\projects\\brand",
      projectId: "share",
    };
    const { rerender } = render(
      <BlockScreen view={paired} banner="" onOpenLocal={onOpen} onScan={onScan} onBack={() => undefined} onCopy={() => undefined} />,
    );
    expect(screen.getByRole("heading", { name: paired.title })).toBeTruthy();
    expect(screen.getByText(paired.body)).toBeTruthy();
    expect(screen.getByText("程序不会覆盖或收走那些修改。")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "打开本机工作区" }));
    expect(onOpen).toHaveBeenCalledTimes(1);
    rerender(
      <BlockScreen
        view={{ ...paired, action: "scan", localPath: "", extra: [] }}
        banner=""
        onOpenLocal={onOpen}
        onScan={onScan}
        onBack={() => undefined}
        onCopy={() => undefined}
      />,
    );
    await user.click(screen.getByRole("button", { name: "去扫描衔接" }));
    expect(onScan).toHaveBeenCalledTimes(1);
    assertPlain(document.body);
  });

  it("预览把基准地址放进网页", () => {
    const doc = withBase("<html><head><title>x</title></head><body></body></html>", "https://asset.localhost/a/");
    expect(doc).toContain('<base href="https://asset.localhost/a/">');
    expect(doc.indexOf("<base")).toBeGreaterThan(doc.indexOf("<head"));
  });
});

function fakeApi(over: Partial<DesignSync>): DesignSync {
  const fail = async () => {
    throw new Error("这次没有做成，共享文件夹保持原样。");
  };
  return {
    home: fail,
    setShareRoot: fail,
    openProject: fail,
    pull: fail,
    commit: fail,
    push: fail,
    handover: fail,
    finishConflict: fail,
    cancelConflict: fail,
    useShareVersion: fail,
    htmlPreview: fail,
    block: fail,
    scan: fail,
    addLocalFolder: fail,
    linkPair: fail,
    openPath: async () => undefined,
    launchOpenDesign: async () => undefined,
    diagnostics: async () => "程序版本: 0.1.0",
    pickFolder: async () => null,
    ...over,
  };
}

describe("界面之间的走动", () => {
  it("从首页能进项目、扫描、冲突和拦住", async () => {
    const user = userEvent.setup();
    const link = vi.fn(async () => ({ kind: "linked" as const, projectId: "dirty" }));
    const htmlPreview = vi.fn(async (_projectId: string, previewPath: string) => ({
      html: previewPath.includes("共享")
        ? "<html><head></head><body><p>share-body</p></body></html>"
        : "<html><head></head><body><p>mine-body</p></body></html>",
      baseHref: "https://asset.localhost/poster/",
    }));
    const api = fakeApi({
      home: async () => ({
        shareRoot: "\\\\nas\\设计",
        notice: "",
        projects: [
          { projectId: "dirty", name: "品牌站", sentence: "有还没提交的修改", screen: "project" },
          { projectId: "share", name: "共享盘", sentence: "这是共享磁盘上的项目，不能在这里改", screen: "block" },
          { projectId: "clash", name: "海报", sentence: "有还没提交的修改", screen: "conflict" },
        ],
      }),
      openProject: async (projectId) => {
        if (projectId === "share") {
          return {
            screen: "block",
            block: {
              title: "这是共享磁盘上的项目，不能在这里改。",
              body: "请回到自己电脑上的 OpenDesign 工作区。",
              extra: [],
              action: "scan",
              localPath: "",
              projectId: "share",
            },
          };
        }
        if (projectId === "clash") {
          return { screen: "conflict", conflict: conflictView("") };
        }
        return { screen: "project", project: dirtyProject() };
      },
      scan: async () => scanView(),
      linkPair: link,
      htmlPreview,
      block: async () => ({
        title: "这是共享磁盘上的项目，不能在这里改。",
        body: "请回到自己电脑上的 OpenDesign 工作区。",
        extra: ["程序不会覆盖或收走那些修改。"],
        action: "open-local",
        localPath: "C:\\projects\\brand",
        projectId: "dirty",
      }),
      handover: async () => ({ kind: "blocked", message: "共享文件夹里有直接修改，不能交给大家" }),
    });
    render(<App api={api} />);
    expect(await screen.findByRole("button", { name: /品牌站/ })).toBeTruthy();
    expect(link).not.toHaveBeenCalled();
    expect(htmlPreview).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "扫描旧项目" }));
    expect(await screen.findByText("标题相同")).toBeTruthy();
    expect(link).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(await screen.findByRole("button", { name: /品牌站/ }));
    await user.click(screen.getByRole("button", { name: "打开项目" }));
    expect((await screen.findByRole("button", { name: "交给大家" }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(await screen.findByRole("button", { name: /共享盘/ }));
    await user.click(screen.getByRole("button", { name: "打开项目" }));
    expect(await screen.findByRole("heading", { name: "这是共享磁盘上的项目，不能在这里改。" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "去扫描衔接" }));
    expect(await screen.findByText("标题相同")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "返回" }));
    await user.click(await screen.findByRole("button", { name: /海报/ }));
    await user.click(screen.getByRole("button", { name: "打开项目" }));
    expect(await screen.findByText("有文件需要在 OpenDesign 里改完再提交")).toBeTruthy();
    expect(await screen.findByTitle("我的版本")).toBeTruthy();
    expect(htmlPreview).toHaveBeenCalled();
    const pngCalls = htmlPreview.mock.calls.filter((call) => String(call[1]).endsWith(".png"));
    expect(pngCalls).toHaveLength(0);
    assertPlain(document.body);
  });
});
