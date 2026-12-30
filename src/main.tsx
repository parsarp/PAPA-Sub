import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ListVideo,
  History,
  Settings2,
  FolderOpen,
  FilePlus2,
  Play,
  Pause,
  Square,
  X,
  FileVideo,
  RotateCcw,
  Captions,
  Download,
  ShieldCheck,
  CircleCheck,
  AudioLines,
} from "lucide-react";
import { translator, errorText } from "./locale";
import { load, Preferences, serialize } from "./settings";
import logo from "../icon.svg";
import "./style.css";

type Job = {
  id: number;
  path: string;
  status:
    "pending" | "processing" | "completed" | "skipped" | "failed" | "cancelled";
  error: string | null;
  elapsed: number;
  updated: number;
};
type Snapshot = {
  jobs: Job[];
  progress: number;
  elapsed: number;
  ready: boolean;
  download: number | null;
  error: string | null;
  running: boolean;
  paused: boolean;
};
const pages = [
  ["Queue", ListVideo],
  ["History", History],
  ["Settings", Settings2],
] as const;
const nameOf = (path: string) => path.split(/[\\/]/).at(-1);
function time(seconds: number, fa: boolean) {
  const n = Math.ceil(seconds);
  if (fa)
    return n < 60
      ? n + " ثانیه"
      : Math.floor(n / 60) + " دقیقه و " + (n % 60) + " ثانیه";
  return n < 60 ? n + "s" : Math.floor(n / 60) + "m " + (n % 60) + "s";
}
function App() {
  const [fa, setFa] = useState(() =>
    (localStorage.getItem("language") ?? navigator.language).startsWith("fa"),
  );
  const t = translator(fa);
  useEffect(() => {
    document.documentElement.lang = fa ? "fa" : "en";
    document.documentElement.dir = fa ? "rtl" : "ltr";
    localStorage.setItem("language", document.documentElement.lang);
  }, [fa]);
  const [page, navigate] = useState<(typeof pages)[number][0]>("Queue");
  const [state, set] = useState<Snapshot>();
  const [notice, warn] = useState("");
  const [drag, highlight] = useState(false);
  const [options, configure] = useState(load);
  const [preview, show] = useState<{ name: string; text: string }>();
  const history = page === "History";
  async function run(action: () => Promise<unknown>) {
    warn("");
    try {
      await action();
    } catch (error) {
      warn(error instanceof Error ? error.message : String(error));
    }
  }
  function add(paths: string[]) {
    navigate("Queue");
    return run(async () => {
      if (!(await invoke<number>("add", { paths })))
        warn("These videos are already in the queue.");
    });
  }
  function pick(folder: boolean) {
    run(async () => {
      const paths = folder
        ? await open({ directory: true })
        : await open({
            multiple: true,
            filters: [
              {
                name: t("Videos"),
                extensions: ["mp4", "mkv", "mov", "avi", "webm", "m4v"],
              },
            ],
          });
      if (paths) await add(typeof paths === "string" ? [paths] : paths);
    });
  }
  useEffect(() => {
    const listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
      highlight(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") add(payload.paths);
    });
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") show(undefined);
    };
    window.addEventListener("keydown", key);
    return () => {
      listener.then((stop) => stop());
      window.removeEventListener("keydown", key);
    };
  }, []);
  useEffect(() => {
    let active = true;
    async function refresh() {
      try {
        const next = await invoke<Snapshot>("snapshot", { history });
        if (active) set(next);
      } catch (error) {
        if (active)
          warn(error instanceof Error ? error.message : String(error));
      }
    }
    refresh();
    const timer = setInterval(refresh, 500);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [history]);
  const command = (action: string, id?: number) =>
    run(() => invoke("control", { action, id }));
  const jobs = state?.jobs ?? [];
  const pending = jobs.filter((j) => j.status === "pending").length;
  const current = jobs.some((j) => j.status === "processing");
  const done = jobs.length - pending - Number(current);
  const fraction = current && state ? state.progress : 0;
  const eta =
    state && fraction > 0
      ? (state.elapsed / fraction) * (1 - fraction + pending)
      : 0;
  const total = jobs.length ? (done + fraction) / jobs.length : 0;
  const setup = (
    <section className="setup">
      <AudioLines />
      <div className="grow">
        <b>{t("English · TinyASR")}</b>
        <small>
          {state?.ready
            ? t("Installed on this device")
            : t("One-time download · 33.7 MiB including voice detection")}
        </small>
      </div>
      {state?.ready ? (
        <span className="good">
          <CircleCheck /> {t("Ready offline")}
        </span>
      ) : state?.download != null ? (
        <>
          <progress value={state.download} max={100} />
          {state.download}%
        </>
      ) : (
        <button
          className="primary"
          onClick={() => run(() => invoke("download"))}
        >
          <Download />
          {t("Download model")}
        </button>
      )}
    </section>
  );
  return (
    <>
      <header>
        <strong>
          <img src={logo} />
          PAPA-Sub
        </strong>
        <nav>
          {pages.map(([label, Icon]) => (
            <button
              key={t(label)}
              aria-current={page === label ? "page" : undefined}
              onClick={() => navigate(label)}
            >
              <Icon />
              {t(label)}
            </button>
          ))}
        </nav>
        <span>
          <ShieldCheck />
          {t("Local processing")}
        </span>
        <button
          className="ghost"
          lang={fa ? "en" : "fa"}
          onClick={() => setFa(!fa)}
        >
          {fa ? "English" : "فارسی"}
        </button>
      </header>
      <main>
        {notice && (
          <aside role="alert">
            {errorText(notice, fa)}
            <button title={t("Dismiss")} onClick={() => warn("")}>
              <X />
            </button>
          </aside>
        )}
        {state?.error && (
          <aside role="alert">{errorText(state.error, fa)}</aside>
        )}
        <div className="title">
          <h1>
            {page === "Queue"
              ? t("Subtitle queue")
              : page === "History"
                ? t("Processing history")
                : t("Settings")}
          </h1>
          {page === "Queue" && (
            <button className="ghost" onClick={() => navigate("Settings")}>
              <Captions />
              {[
                "SRT",
                options.vtt && "VTT",
                options.txt && "TXT",
                options.embed && t("Video"),
              ]
                .filter(Boolean)
                .join(" + ")}
              <Settings2 />
            </button>
          )}
        </div>
        {!state ? (
          <p>{t("Loading queue…")}</p>
        ) : page === "Settings" ? (
          <>
            {setup}
            <Preferences
              t={t}
              value={options}
              save={(draft) =>
                run(async () => {
                  serialize(draft);
                  localStorage.setItem("settings", JSON.stringify(draft));
                  configure(draft);
                  navigate("Queue");
                })
              }
            />
          </>
        ) : (
          <>
            {!history && (
              <>
                {!state.ready && setup}
                <section className={"drop " + (jobs.length ? "compact" : "")}>
                  <div className="wave" aria-hidden>
                    {Array.from({ length: 29 }, (_, i) => (
                      <i
                        key={i}
                        style={{
                          height:
                            6 +
                            Math.abs(
                              Math.cos(i * 0.64) * Math.sin(i * 0.31) * 44,
                            ),
                        }}
                      />
                    ))}
                  </div>
                  <div>
                    <h2>{t("Drop videos or folders here")}</h2>
                    <small>MP4, MKV, MOV, AVI, WebM, M4V</small>
                  </div>
                  <div className="actions">
                    <button className="primary" onClick={() => pick(false)}>
                      <FilePlus2 />
                      {t("Add videos")}
                    </button>
                    <button onClick={() => pick(true)}>
                      <FolderOpen />
                      {t("Add folder")}
                    </button>
                  </div>
                </section>
                <div className="bar">
                  <h2>
                    {t("Videos")} <em>{jobs.length}</em>
                  </h2>
                  {done > 0 && (
                    <button className="ghost" onClick={() => command("clear")}>
                      {t("Clear finished")}
                    </button>
                  )}
                </div>
              </>
            )}
            {history && (
              <p>
                {t("Last 300 results")} ·{" "}
                {jobs.filter((j) => j.status === "completed").length}{" "}
                {t("completed")}·{" "}
                {jobs.filter((j) => j.status === "failed").length} {t("failed")}
              </p>
            )}
            {!jobs.length && (
              <p className="empty">
                {history
                  ? t("Finished videos will appear here.")
                  : t(
                      "Add a video to create English subtitles beside the original file.",
                    )}
              </p>
            )}
            {jobs.map((j) => (
              <article key={j.id}>
                <FileVideo />
                <div className="grow" title={j.path}>
                  <b dir="auto">{nameOf(j.path)}</b>
                  <small dir={history ? undefined : "ltr"}>
                    {history
                      ? new Date(j.updated * 1000).toLocaleString(
                          fa ? "fa-IR" : "en",
                        ) +
                        " · " +
                        time(j.elapsed, fa)
                      : j.path}
                  </small>
                  {j.status === "processing" && (
                    <progress max={1} value={fraction} />
                  )}
                  {j.error && (
                    <div className="error">{errorText(j.error, fa)}</div>
                  )}
                </div>
                <span className={j.status}>
                  {j.status === "processing"
                    ? (state.paused ? t("Paused") : t("processing")) +
                      " " +
                      Math.floor(fraction * 100) +
                      "%"
                    : t(j.status)}
                </span>
                {["completed", "skipped"].includes(j.status) && (
                  <button
                    title={t("Preview SRT")}
                    onClick={() =>
                      run(async () =>
                        show({
                          name: nameOf(j.path) ?? j.path,
                          text: await invoke<string>("preview", { id: j.id }),
                        }),
                      )
                    }
                  >
                    <Captions />
                  </button>
                )}
                {!history && ["failed", "cancelled"].includes(j.status) && (
                  <button
                    title={t("Return to queue")}
                    onClick={() => command("retry", j.id)}
                  >
                    <RotateCcw />
                  </button>
                )}
                <button
                  title={t("Open folder")}
                  onClick={() => run(() => invoke("reveal", { id: j.id }))}
                >
                  <FolderOpen />
                </button>
                {!history && j.status !== "processing" && (
                  <button
                    title={t("Remove from queue")}
                    onClick={() => command("remove", j.id)}
                  >
                    <X />
                  </button>
                )}
              </article>
            ))}
          </>
        )}
      </main>
      {page === "Queue" && state && (
        <footer>
          <div className="grow">
            <b>
              {fa
                ? done + " از " + jobs.length + " پایان‌یافته"
                : done + " of " + jobs.length + " finished"}
            </b>{" "}
            · {Math.floor(total * 100)}%{" "}
            {eta > 0 &&
              !state.paused &&
              (fa
                ? " · حدود " + time(eta, fa) + " باقی مانده"
                : " · About " + time(eta, fa) + " left")}
            <progress value={total} max={1} />
          </div>
          {state.running ? (
            <>
              <button onClick={() => command("cancel")}>
                <Square />
                {t("Cancel")}
              </button>
              <button
                className="primary"
                onClick={() => command(state.paused ? "resume" : "pause")}
              >
                {state.paused ? (
                  <>
                    <Play />
                    {t("Resume")}
                  </>
                ) : (
                  <>
                    <Pause />
                    {t("Pause")}
                  </>
                )}
              </button>
            </>
          ) : (
            <button
              className="primary"
              disabled={!state.ready || !pending}
              onClick={() =>
                run(() => invoke("start", { settings: serialize(options) }))
              }
            >
              <Play />
              {t("Start queue")}
            </button>
          )}
        </footer>
      )}
      {drag && <div className="overlay">{t("Drop to add videos")}</div>}
      {preview && (
        <div className="overlay" onClick={() => show(undefined)}>
          <section
            role="dialog"
            aria-label={t("Subtitle preview")}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="bar">
              <b>{preview.name}</b>
              <button
                autoFocus
                title={t("Close")}
                onClick={() => show(undefined)}
              >
                <X />
              </button>
            </div>
            <pre dir="ltr">{preview.text}</pre>
          </section>
        </div>
      )}
    </>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
