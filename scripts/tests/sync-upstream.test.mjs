import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { syncUpstream } from "../lib/sync-upstream.mjs";

const stable = { tag_name: "v1.2.3", draft: false, prerelease: false, published_at: "2026-01-01T00:00:00Z" };

test("only a published vX.Y.Z release can select a commit", () => {
  for (const override of [
    { draft: true }, { prerelease: true }, { published_at: null }, { published_at: "pending" },
    { tag_name: "main" }, { tag_name: "v1.2.3-beta.1" },
  ]) {
    assert.throws(() => syncUpstream({ ...stable, ...override }), /稳定版|stable/);
  }
});

test("sync merges the release once, keeping fork commits and excluding later upstream work and tags", (context) => {
  const root = mkdtempSync(join(tmpdir(), "argus-sync-"));
  context.after(() => rmSync(root, { recursive: true, force: true }));
  const upstream = join(root, "upstream");
  const fork = join(root, "fork");
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, encoding: "utf8", windowsHide: true }).trim();
  const configure = (cwd) => {
    git(cwd, "config", "user.name", "Argus Test");
    git(cwd, "config", "user.email", "argus@example.org");
    git(cwd, "config", "commit.gpgsign", "false");
    git(cwd, "config", "tag.gpgsign", "false");
  };
  const commit = (cwd, message) => git(cwd, "commit", "--quiet", "--allow-empty", "-m", message);
  git(root, "init", "-q", "-b", "main", upstream);
  configure(upstream);
  commit(upstream, "base");
  git(root, "clone", "-q", upstream, fork);
  configure(fork);
  commit(fork, "fork");
  commit(upstream, "stable");
  git(upstream, "tag", "-a", stable.tag_name, "-m", "stable");
  commit(upstream, "later");
  assert.equal(syncUpstream(stable, fork, upstream).merged, true);
  assert.equal(git(fork, "log", "-1", "--format=%s", "HEAD^1"), "fork");
  assert.equal(git(fork, "rev-parse", "HEAD^2"), git(upstream, "rev-parse", "HEAD^"));
  assert.equal(git(fork, "tag"), "");
  assert.equal(syncUpstream(stable, fork, upstream).merged, false);
  git(fork, "switch", "-q", "-c", "topic");
  assert.throws(() => syncUpstream(stable, fork, upstream), /main/);
  git(fork, "switch", "-q", "main");
  writeFileSync(join(fork, "pending"), "local edit");
  assert.throws(() => syncUpstream(stable, fork, upstream), /main/);
});
