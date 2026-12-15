import { execFileSync } from "node:child_process";
import { t } from "./console-language.mjs";
import { isStableVersion, PACKAGE_REPO } from "./packages.mjs";

/** Fetch a published stable tag outside refs/tags, where v* would trigger a release on push. */
export function syncUpstream(release, cwd, repository = `${PACKAGE_REPO}.git`) {
  const tag = release?.tag_name;
  const published = release?.published_at;
  if (
    release?.draft !== false || release.prerelease !== false ||
    typeof published !== "string" || !Number.isFinite(Date.parse(published)) ||
    typeof tag !== "string" || !tag.startsWith("v") || !isStableVersion(tag.slice(1))
  ) {
    throw Error(t("上游发布缺少有效的稳定版标签。", "The upstream release has no valid stable tag."));
  }
  const git = (...args) => execFileSync("git", args, { cwd, encoding: "utf8", windowsHide: true }).trim();
  const ref = `refs/argus/upstream/${tag}`;
  git("fetch", "--no-tags", "--no-write-fetch-head", "--no-recurse-submodules", repository, `refs/tags/${tag}:${ref}`);
  const commit = git("rev-parse", "--verify", `${ref}^{commit}`);
  if (git("branch", "--show-current") !== "main" || git("status", "--porcelain", "--untracked-files=normal")) {
    throw Error(t("请在工作区干净的 main 分支同步。", "Sync on main with a clean working tree."));
  }
  if (git("merge-base", "HEAD", commit) === commit) return { tag, merged: false };
  git("merge", "--no-ff", "--no-stat", "-m", `chore: 同步上游稳定版 ${tag}`, commit);
  return { tag, merged: true };
}
