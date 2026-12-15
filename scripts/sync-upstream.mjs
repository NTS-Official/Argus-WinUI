// Merge only the latest published stable release into the fork's local main.
import { resolve } from "node:path";
import { t } from "./lib/console-language.mjs";
import { syncUpstream } from "./lib/sync-upstream.mjs";

const response = await fetch("https://api.github.com/repos/Ray-lea/Argus/releases/latest", {
  headers: { accept: "application/vnd.github+json" },
  signal: AbortSignal.timeout(30000),
});
if (!response.ok) {
  throw Error(t(`无法读取上游稳定版，GitHub 返回 ${response.status}`, `Cannot read the upstream release, GitHub returned ${response.status}`));
}
const { tag, merged } = syncUpstream(await response.json(), resolve(import.meta.dirname, ".."));
console.log(merged ? t(`已合并上游 ${tag}。`, `Merged upstream ${tag}.`) : t(`当前分支已包含 ${tag}。`, `This branch already includes ${tag}.`));
