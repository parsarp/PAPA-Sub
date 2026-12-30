import { execFileSync } from "node:child_process";
const windows = process.platform === "win32";
if (process.arch !== "x64" || (!windows && process.platform !== "linux"))
  throw new Error("PAPA-Sub requires Windows or Linux x64");
const build = "src-tauri/target/milmmt";
execFileSync(
  "cmake",
  ["-S", "src-tauri/milmmt", "-B", build, "-DCMAKE_BUILD_TYPE=Release"],
  { stdio: "inherit" },
);
execFileSync(
  "cmake",
  [
    "--build",
    build,
    "--config",
    "Release",
    "--target",
    "papa-milmmt",
    "--parallel",
    "4",
  ],
  { stdio: "inherit" },
);
