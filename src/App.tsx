import { useEffect, useState } from "react";
import type {
  BlockView,
  ConflictView,
  DesignSync,
  HomeView,
  Opened,
  ProjectView,
  ScanView,
} from "./api";
import { copied, loading } from "./copy";
import { textOf } from "./format";
import { BlockScreen } from "./screens/BlockScreen";
import { ConflictScreen, type PreviewState } from "./screens/ConflictScreen";
import { HomeScreen } from "./screens/HomeScreen";
import { ProjectScreen } from "./screens/ProjectScreen";
import { ScanScreen } from "./screens/ScanScreen";

type Route =
  | { name: "loading" }
  | { name: "home"; view: HomeView; selected: string; shareOpen: boolean; draft: string }
  | { name: "project"; view: ProjectView; note: string; checked: Record<string, boolean> }
  | { name: "scan"; view: ScanView; folder: string; localPick: string; remotePick: string }
  | { name: "conflict"; view: ConflictView; note: string }
  | { name: "block"; view: BlockView };

export function App(props: { api: DesignSync }) {
  const { api } = props;
  const [route, setRoute] = useState<Route>({ name: "loading" });
  const [banner, setBanner] = useState("");
  const [busy, setBusy] = useState(false);
  const [previews, setPreviews] = useState<Record<string, PreviewState>>({});

  useEffect(() => {
    let live = true;
    api
      .home()
      .then((view) => {
        if (!live) {
          return;
        }
        setRoute({
          name: "home",
          view,
          selected: "",
          shareOpen: view.shareRoot.length === 0,
          draft: view.shareRoot,
        });
      })
      .catch((err: unknown) => {
        if (!live) {
          return;
        }
        setBanner(textOf(err));
        setRoute({
          name: "home",
          view: { shareRoot: "", notice: "", projects: [] },
          selected: "",
          shareOpen: true,
          draft: "",
        });
      });
    return () => {
      live = false;
    };
  }, [api]);

  useEffect(() => {
    if (route.name !== "conflict") {
      return;
    }
    const view = route.view;
    let live = true;
    const wanted: string[] = [];
    for (const item of view.items) {
      if (!item.html) {
        continue;
      }
      if (!item.missingMine) {
        wanted.push(item.minePreview);
      }
      if (!item.missingShare) {
        wanted.push(item.sharePreview);
      }
    }
    for (const previewPath of wanted) {
      api
        .htmlPreview(view.projectId, previewPath)
        .then((preview) => {
          if (live) {
            setPreviews((current) => ({ ...current, [previewPath]: preview }));
          }
        })
        .catch((err: unknown) => {
          if (live) {
            setPreviews((current) => ({ ...current, [previewPath]: { error: textOf(err) } }));
          }
        });
    }
    return () => {
      live = false;
    };
  }, [api, route]);

  async function copyDiagnostics(projectId: string) {
    try {
      const text = await api.diagnostics(projectId);
      await navigator.clipboard.writeText(text);
      setBanner(copied);
    } catch (err: unknown) {
      setBanner(textOf(err));
    }
  }

  function showOpened(opened: Opened) {
    if (opened.screen === "project") {
      const checked: Record<string, boolean> = {};
      for (const file of opened.project.changes) {
        checked[file.path] = file.checkedByDefault;
      }
      setRoute({ name: "project", view: opened.project, note: "", checked });
      return;
    }
    if (opened.screen === "conflict") {
      setPreviews({});
      setRoute({ name: "conflict", view: opened.conflict, note: "" });
      return;
    }
    setRoute({ name: "block", view: opened.block });
  }

  async function openId(projectId: string) {
    setBusy(true);
    setBanner("");
    try {
      showOpened(await api.openProject(projectId));
    } catch (err: unknown) {
      setBanner(textOf(err));
    } finally {
      setBusy(false);
    }
  }

  async function run(projectId: string, action: () => Promise<{ kind: string; message: string }>) {
    setBusy(true);
    setBanner("");
    try {
      const result = await action();
      if (result.kind === "conflict") {
        showOpened(await api.openProject(projectId));
        return;
      }
      if (result.kind === "blocked") {
        setRoute({ name: "block", view: await api.block(projectId) });
        return;
      }
      const opened = await api.openProject(projectId);
      showOpened(opened);
      if (opened.screen === "project" && opened.project.resumeSentence) {
        setBanner("");
      } else {
        setBanner(result.message);
      }
    } catch (err: unknown) {
      setBanner(textOf(err));
    } finally {
      setBusy(false);
    }
  }

  async function goHome() {
    setBusy(true);
    setBanner("");
    try {
      const view = await api.home();
      setRoute({
        name: "home",
        view,
        selected: "",
        shareOpen: false,
        draft: view.shareRoot,
      });
    } catch (err: unknown) {
      setBanner(textOf(err));
    } finally {
      setBusy(false);
    }
  }

  async function goScan() {
    setBusy(true);
    setBanner("");
    try {
      const view = await api.scan();
      setRoute({ name: "scan", view, folder: "", localPick: "", remotePick: "" });
    } catch (err: unknown) {
      setBanner(textOf(err));
    } finally {
      setBusy(false);
    }
  }

  if (route.name === "loading") {
    return <p className="loading">{loading}</p>;
  }

  if (route.name === "home") {
    return (
      <HomeScreen
        view={route.view}
        selected={route.selected}
        shareOpen={route.shareOpen}
        draft={route.draft}
        banner={banner}
        onSelect={(id) => setRoute({ ...route, selected: id })}
        onOpen={() => {
          if (route.selected) {
            void openId(route.selected);
          }
        }}
        onScan={() => {
          void goScan();
        }}
        onToggleShare={() => setRoute({ ...route, shareOpen: !route.shareOpen })}
        onDraft={(draft) => setRoute({ ...route, draft })}
        onSaveShare={() => {
          void (async () => {
            setBusy(true);
            setBanner("");
            try {
              await api.setShareRoot(route.draft);
              const view = await api.home();
              setRoute({ name: "home", view, selected: "", shareOpen: false, draft: view.shareRoot });
            } catch (err: unknown) {
              setBanner(textOf(err));
            } finally {
              setBusy(false);
            }
          })();
        }}
        onCopy={() => {
          void copyDiagnostics("");
        }}
      />
    );
  }

  if (route.name === "project") {
    const projectId = route.view.projectId;
    const paths = route.view.changes.filter((file) => route.checked[file.path]).map((file) => file.path);
    return (
      <ProjectScreen
        view={route.view}
        note={route.note}
        checked={route.checked}
        banner={banner}
        busy={busy}
        onNote={(note) => setRoute({ ...route, note })}
        onToggle={(path, value) => setRoute({ ...route, checked: { ...route.checked, [path]: value } })}
        onPull={() => {
          void run(projectId, () => api.pull(projectId));
        }}
        onCommit={() => {
          void run(projectId, () => api.commit(projectId, paths, route.note));
        }}
        onPush={() => {
          void run(projectId, () => api.push(projectId));
        }}
        onHandover={() => {
          void run(projectId, () => api.handover(projectId));
        }}
        onBack={() => {
          void goHome();
        }}
        onCopy={() => {
          void copyDiagnostics(projectId);
        }}
      />
    );
  }

  if (route.name === "scan") {
    return (
      <ScanScreen
        view={route.view}
        folder={route.folder}
        localPick={route.localPick}
        remotePick={route.remotePick}
        banner={banner}
        busy={busy}
        onFolder={(folder) => setRoute({ ...route, folder })}
        onAdd={() => {
          void (async () => {
            const typed = route.folder.trim();
            const path = typed || (await api.pickFolder()) || "";
            if (!path) {
              return;
            }
            setBusy(true);
            setBanner("");
            try {
              const view = await api.addLocalFolder(path);
              setRoute({ name: "scan", view, folder: "", localPick: "", remotePick: "" });
            } catch (err: unknown) {
              setBanner(textOf(err));
            } finally {
              setBusy(false);
            }
          })();
        }}
        onLocalPick={(localPick) => setRoute({ ...route, localPick })}
        onRemotePick={(remotePick) => setRoute({ ...route, remotePick })}
        onLink={(localPath, remotePath) => {
          void (async () => {
            setBusy(true);
            setBanner("");
            try {
              const result = await api.linkPair(localPath, remotePath);
              if (result.kind === "blocked") {
                setRoute({ name: "block", view: result.block });
                return;
              }
              showOpened(await api.openProject(result.projectId));
            } catch (err: unknown) {
              setBanner(textOf(err));
            } finally {
              setBusy(false);
            }
          })();
        }}
        onContinue={(projectId) => {
          void openId(projectId);
        }}
        onBack={() => {
          void goHome();
        }}
        onCopy={() => {
          void copyDiagnostics("");
        }}
      />
    );
  }

  if (route.name === "conflict") {
    const projectId = route.view.projectId;
    return (
      <ConflictScreen
        view={route.view}
        note={route.note}
        previews={previews}
        banner={banner}
        busy={busy}
        onNote={(note) => setRoute({ ...route, note })}
        onUseShare={(relative) => {
          void (async () => {
            setBusy(true);
            setBanner("");
            try {
              const view = await api.useShareVersion(projectId, relative);
              setRoute({ name: "conflict", view, note: route.note });
            } catch (err: unknown) {
              setBanner(textOf(err));
            } finally {
              setBusy(false);
            }
          })();
        }}
        onOpenFile={(path) => {
          void api.openPath(path).catch((err: unknown) => setBanner(textOf(err)));
        }}
        onOpenWorkspace={() => {
          void api.openPath(route.view.localPath).catch((err: unknown) => setBanner(textOf(err)));
        }}
        onOpenDesign={() => {
          void api.launchOpenDesign().catch((err: unknown) => setBanner(textOf(err)));
        }}
        onFinish={() => {
          void run(projectId, () => api.finishConflict(projectId, route.note));
        }}
        onCancel={() => {
          void run(projectId, () => api.cancelConflict(projectId));
        }}
        onBack={() => {
          void goHome();
        }}
        onCopy={() => {
          void copyDiagnostics(projectId);
        }}
      />
    );
  }

  return (
    <BlockScreen
      view={route.view}
      banner={banner}
      onOpenLocal={() => {
        void api.openPath(route.view.localPath).catch((err: unknown) => setBanner(textOf(err)));
      }}
      onScan={() => {
        void goScan();
      }}
      onBack={() => {
        void goHome();
      }}
      onCopy={() => {
        void copyDiagnostics(route.view.projectId);
      }}
    />
  );
}
