import assert from "node:assert/strict";
import test from "node:test";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import {
  assertAged,
  assertEqualProvenance,
  fetchWithRetry,
  parseActionUses,
  parseCargoLock,
  parseUvLock,
  rustManifestUrl,
  selectGithubToken,
  validateBootstrapPin,
  validateCargoToolPins,
  validateDownloadScripts,
  validateExceptions,
  validateFirstParty,
  validateRustToolchainPins,
  selectShellFiles,
  shellFilesUnder,
  validateSupplyChainTestLists,
  validateWorkflowSecurity,
  verifyRustToolchains,
} from "./check-supply-chain.mjs";

const NOW = new Date("2026-08-09T12:00:00Z");

test("fresh and undated releases fail closed", () => {
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "cargo", name: "example", version: "1.0.0", publishedAt: "2026-08-01T00:00:00Z" },
        NOW,
        14,
        [],
      ),
    /has not cleared the 14-day cool-off/,
  );
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "example", version: "1.0.0", publishedAt: undefined },
        NOW,
        14,
        [],
      ),
    /missing a valid publication time/,
  );
});

test("only a complete, matching, unexpired exception bypasses release age", () => {
  const exception = {
    id: "first-party-example",
    ecosystem: "npm",
    name: "example",
    version: "1.0.0",
    reason: "First-party tool pinned to the reviewed release.",
    approvedBy: "Repository maintainers in AGENTS.md",
    approvedAt: "2026-08-01T00:00:00Z",
    expiresAt: "2026-08-15T00:00:00Z",
    followUp: "Remove the exception after the release clears the normal cool-off.",
  };

  validateExceptions([exception]);
  assert.doesNotThrow(() =>
    assertAged(
      { ecosystem: "npm", name: "example", version: "1.0.0", publishedAt: "2026-08-01T00:00:00Z" },
      NOW,
      14,
      [exception],
    ),
  );
  assert.throws(() => validateExceptions([{ ...exception, followUp: "" }]), /followUp/);
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "example", version: "2.0.0", publishedAt: "2026-08-01T00:00:00Z" },
        NOW,
        14,
        [exception],
      ),
    /has not cleared/,
  );
});

test("provenance mismatch is never an age exception", () => {
  assert.throws(
    () => assertEqualProvenance("crate checksum", "sha256:expected", "sha256:actual"),
    /crate checksum mismatch/,
  );
});

test("provenance requests retry only transient failures", async () => {
  const statuses = [503, 429, 200];
  const attempts = [];
  const response = await fetchWithRetry(
    "https://example.invalid/provenance",
    {},
    async () => {
      const status = statuses.shift();
      attempts.push(status);
      return { ok: status === 200, status };
    },
    async () => {},
  );
  assert.equal(response.status, 200);
  assert.deepEqual(attempts, [503, 429, 200]);

  await assert.rejects(
    () =>
      fetchWithRetry(
        "https://example.invalid/missing",
        {},
        async () => ({ ok: false, status: 404 }),
        async () => {},
      ),
    /failed \(404\)/,
  );
});

test("GitHub provenance prefers explicit tokens and supports local gh credentials", () => {
  assert.equal(
    selectGithubToken({ GITHUB_TOKEN: " workflow-token ", GH_TOKEN: "gh-token" }, "local-token"),
    "workflow-token",
  );
  assert.equal(selectGithubToken({ GH_TOKEN: " gh-token " }, "local-token"), "gh-token");
  assert.equal(selectGithubToken({}, " local-token\n"), "local-token");
  assert.equal(selectGithubToken({}, ""), undefined);
});

test("every shell downloader is explicitly inventoried", () => {
  const files = [
    { path: "scripts/reviewed.sh", text: "curl https://example.invalid/tool" },
    { path: "scripts/local.sh", text: "cargo test" },
  ];
  assert.doesNotThrow(() => validateDownloadScripts(files, new Set(["scripts/reviewed.sh"])));
  assert.throws(() => validateDownloadScripts(files, new Set()), /absent from the bootstrap inventory/);
});

test("only shell scripts are selected from a git listing", () => {
  assert.deepEqual(selectShellFiles("scripts/a.sh\0scripts/b.mjs\0.claude/hooks/c.sh\0"), [
    "scripts/a.sh",
    ".claude/hooks/c.sh",
  ]);
  assert.deepEqual(selectShellFiles(""), []);
});

// A git worktree under `.claude/worktrees/` is where Claude Code puts one by default, so
// this is the ordinary state of an agent host rather than an exotic layout. Its files are
// untracked here and belong to another checkout, so they can never be inventoried: a
// filesystem walk made the gate permanently unrunnable and blamed a hook for it. Build a
// real nested worktree rather than a fake `.git` entry, because the bug was git's own
// notion of tracking, not a name.
test("a nested worktree's untracked downloader is outside the scanned set", async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), "fdu-supply-chain-"));
  const git = (...args) =>
    execFileSync("git", ["-c", "user.email=t@example.invalid", "-c", "user.name=T", ...args], {
      cwd: root,
      encoding: "utf8",
      stdio: "pipe",
    });
  try {
    git("init", "-b", "main");
    await mkdir(path.join(root, "scripts"), { recursive: true });
    await writeFile(path.join(root, "scripts", "reviewed.sh"), "curl https://example.invalid/tool\n");
    git("add", "scripts/reviewed.sh");
    git("commit", "-m", "seed");

    git("worktree", "add", "--detach", path.join(".claude", "worktrees", "agent-a0cd8952"), "HEAD");
    const nestedHooks = path.join(root, ".claude", "worktrees", "agent-a0cd8952", ".claude", "hooks");
    await mkdir(nestedHooks, { recursive: true });
    await writeFile(path.join(nestedHooks, "tbd-closing-reminder.sh"), "npx some-tool\n");

    const files = await shellFilesUnder(root, [".claude", ".codex", "scripts"]);
    const paths = files.map((file) => file.path);

    assert.deepEqual(paths, ["scripts/reviewed.sh"]);
    // The inventory can only ever name tracked files, so the real assertion is that this
    // does not fail — which is what `make check` could not get past.
    assert.doesNotThrow(() => validateDownloadScripts(files, new Set(["scripts/reviewed.sh"])));
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test("GitHub actions must use an exact commit", () => {
  assert.throws(
    () => parseActionUses([{ path: ".github/workflows/ci.yml", text: "- uses: actions/checkout@v6\n" }]),
    /must pin an exact 40-character commit/,
  );
  assert.deepEqual(
    parseActionUses([
      {
        path: ".github/workflows/ci.yml",
        text: "- uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803\n",
      },
    ]),
    [
      {
        path: ".github/workflows/ci.yml",
        repository: "actions/checkout",
        revision: "d23441a48e516b6c34aea4fa41551a30e30af803",
      },
    ],
  );
});

test("pull-request workflows use least privilege and gate all executable jobs", () => {
  const revision = "d23441a48e516b6c34aea4fa41551a30e30af803";
  const valid = `name: CI
on:
  pull_request:
permissions:
  contents: read
jobs:
  supply-chain:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: node --test scripts/check-supply-chain.test.mjs
      - run: node scripts/check-supply-chain.mjs
        env:
          GITHUB_TOKEN: \${{ github.token }}
  test:
    needs: supply-chain
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@${revision}
        with:
          persist-credentials: false
      - run: npm ci --ignore-scripts
`;
  assert.doesNotThrow(() =>
    validateWorkflowSecurity([{ path: ".github/workflows/ci.yml", text: valid }]),
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: valid.replace("contents: read", "contents: write") },
      ]),
    /grant only contents: read/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace("persist-credentials: false", "persist-credentials: true"),
        },
      ]),
    /persist-credentials: false/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        { path: ".github/workflows/ci.yml", text: valid.replace("npm ci --ignore-scripts", "npm ci\n        cache: npm") },
      ]),
    /cache writes are forbidden/,
  );
  assert.throws(
    () =>
      validateWorkflowSecurity([
        {
          path: ".github/workflows/ci.yml",
          text: valid.replace("          GITHUB_TOKEN: \${{ github.token }}\n", ""),
        },
      ]),
    /must authenticate with the least-privilege workflow token/,
  );
});

test("every provenance job runs the supply-chain tests make supply-chain runs", () => {
  const packageText = JSON.stringify({
    scripts: {
      "test:supply-chain":
        "node --test scripts/check-supply-chain.test.mjs scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs",
    },
  });
  const step = (files) => ({
    path: ".github/workflows/ci.yml",
    text: `    steps:\n      - run: node --test scripts/check-supply-chain.test.mjs ${files}\n      - run: node scripts/check-supply-chain.mjs\n`,
  });
  assert.doesNotThrow(() =>
    validateSupplyChainTestLists(packageText, [
      step("scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs"),
      // Order is free.
      step("scripts/cargo-target.test.mjs scripts/check-uv-version.test.mjs"),
      { path: ".github/workflows/other.yml", text: "      - run: node --test scripts/unrelated.test.mjs\n" },
    ]),
  );
  // The drift this exists for: a test added to package.json and to no workflow.
  assert.throws(
    () => validateSupplyChainTestLists(packageText, [step("scripts/check-uv-version.test.mjs")]),
    /ci\.yml: the supply-chain tests must be the files npm run test:supply-chain runs/,
  );
  assert.throws(
    () =>
      validateSupplyChainTestLists(packageText, [
        step("scripts/check-uv-version.test.mjs scripts/cargo-target.test.mjs scripts/extra.test.mjs"),
      ]),
    /must be the files npm run test:supply-chain runs/,
  );
  assert.throws(
    () =>
      validateSupplyChainTestLists(
        JSON.stringify({ scripts: { "test:supply-chain": "node --test a.test.mjs && node b.mjs" } }),
        [],
      ),
    /must be a single node --test command/,
  );
});

test("Cargo registry entries require checksums", () => {
  const lock = `version = 4

[[package]]
name = "example"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
`;
  assert.throws(() => parseCargoLock(lock), /example@1.0.0 is missing a checksum/);
});

test("uv registry artifacts require hashes and upload times", () => {
  const lock = `version = 1
revision = 3

[[package]]
name = "example"
version = "1.0.0"
source = { registry = "https://pypi.org/simple" }
wheels = [
    { url = "https://files.pythonhosted.org/example.whl", hash = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
]
`;
  assert.throws(() => parseUvLock(lock), /example@1.0.0 artifact is missing an upload time/);
});

const PIN = {
  name: "get-tbd",
  version: "0.7.1",
  versionSource: {
    file: ".tbd/config.yml",
    key: "tbd_fallback_version",
    variable: "configured_fallback_version",
  },
};
const CONFIG = "tbd_format: f08\ntbd_fallback_version: 0.7.1\n";

test("an inline pin is accepted", () => {
  validateBootstrapPin("hook.sh", 'npx --yes get-tbd@0.7.1 closing\n', { name: "get-tbd", version: "0.7.1" }, null);
});

test("indirection is accepted only when its source declares the pinned version", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  validateBootstrapPin("hook.sh", hook, PIN, CONFIG);
});

test("indirection whose source pins a different version fails closed", () => {
  // The whole risk of reading the version at run time: the file the hook trusts could
  // drift away from the reviewed pin without the hook itself changing at all.
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, "tbd_fallback_version: 0.9.9\n"),
    /declares tbd_fallback_version 0\.9\.9, but the bootstrap pin is get-tbd@0\.7\.1/,
  );
});

test("indirection whose source omits the key fails closed", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, "tbd_format: f08\n"),
    /does not declare tbd_fallback_version/,
  );
});

test("an npx line resolving through some other variable is unreviewed", () => {
  const hook = 'npx --yes "get-tbd@$SOMETHING_ELSE" closing\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /must use only the exact bootstrap get-tbd@0\.7\.1/,
  );
});

test("@latest is rejected even beside a correct pin", () => {
  const hook = 'npx --yes get-tbd@0.7.1 closing\nnpx --yes get-tbd@latest other\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /must not resolve get-tbd through @latest/,
  );
});

test("a second npx line escaping the pin is caught", () => {
  const hook = 'npx --yes "get-tbd@$configured_fallback_version" closing\nnpx --yes some-other-tool run\n';
  assert.throws(
    () => validateBootstrapPin("hook.sh", hook, PIN, CONFIG),
    /unreviewed npx execution/,
  );
});

const RUST_TOOLCHAINS = [
  { version: "1.100.0", files: ["rust-toolchain.toml", "ci.yml"] },
  { version: "beta-2026-11-14", files: ["ci.yml"] },
];

function rustStep(comment, toolchain) {
  return (
    `      - uses: dtolnay/rust-toolchain@2c7215f132e9ebf062739d9130488b56d53c060c # ${comment}\n` +
    `        with:\n          toolchain: ${toolchain}\n`
  );
}

test("Rust pins are read from the keys that select a toolchain", () => {
  validateRustToolchainPins(RUST_TOOLCHAINS, {
    "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
    "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("beta-2026-11-14", '"beta-2026-11-14"'),
  });
});

test("a Rust version present only outside the toolchain keys is not a pin", () => {
  const drifted = {
    // The action's trailing comment still names the reviewed version.
    "a comment beside a drifted toolchain input": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
      "ci.yml": rustStep("1.100.0", "1.100.1") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
    "one job drifted while another still pins": {
      "rust-toolchain.toml": '[toolchain]\nchannel = "1.100.0"\n',
      "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("1.100.0", "1.100.1") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
    "a commented-out channel": {
      "rust-toolchain.toml": '[toolchain]\n# channel = "1.100.0"\nchannel = "1.100.1"\n',
      "ci.yml": rustStep("1.100.0", "1.100.0") + rustStep("beta-2026-11-14", "beta-2026-11-14"),
    },
  };
  for (const [label, texts] of Object.entries(drifted)) {
    // Every drifted file still contains the version string, which is all a substring
    // check can see.
    assert(Object.values(texts).every((text) => text.includes("1.100.0")), label);
    assert.throws(() => validateRustToolchainPins(RUST_TOOLCHAINS, texts), /pins Rust 1\.100\.1/, label);
  }
});

const DIST = "https://static.rust-lang.org/dist";

// A channel manifest's shape: cargo's version comes before rustc's, so a reader that takes
// the first `version` it finds reads the wrong package.
function channelManifest(date, rustc) {
  return (
    `manifest-version = "2"\ndate = "${date}"\n\n` +
    `[pkg.cargo]\nversion = "0.101.0 (5d0d2a8a1 2026-11-04)"\n\n` +
    `[pkg.rustc]\nversion = "${rustc}"\ngit_commit_hash = "0ef1bc386059596dada8fb65b50425aab2ea637a"\n\n` +
    `[pkg.rustc.target.x86_64-unknown-linux-gnu]\navailable = true\n`
  );
}

const RUST_1_100_0 = channelManifest("2026-11-12", "1.100.0 (0ef1bc386 2026-11-09)");
const RUST_1_100_1 = channelManifest("2026-11-27", "1.100.1 (20ddd0171 2026-11-25)");
const RUST_BETA = channelManifest("2026-11-14", "1.101.0-beta.2 (63931fb6b 2026-11-12)");
const MANIFESTS = {
  [`${DIST}/channel-rust-1.100.0.toml`]: RUST_1_100_0,
  [`${DIST}/channel-rust-1.100.1.toml`]: RUST_1_100_1,
  [`${DIST}/2026-11-14/channel-rust-beta.toml`]: RUST_BETA,
};
// The day review B ran its probe: 1.100.0 has cleared the cool-off, 1.100.1 has not.
const RUST_CONTEXT = {
  now: new Date("2026-12-01T12:00:00Z"),
  minimumAgeDays: 14,
  exceptions: [],
  firstParty: [],
};

function serveManifests(manifests) {
  return async (url) => {
    if (!Object.hasOwn(manifests, url)) {
      throw new Error(`fetched an unserved manifest: ${url}`);
    }
    return Buffer.from(manifests[url]);
  };
}

function rustEntry(version, manifest, text) {
  return { version, manifest, sha256: createHash("sha256").update(text).digest("hex"), files: [] };
}

test("a Rust manifest is named by its version, for versions whose manifest never changes", () => {
  assert.equal(rustManifestUrl("1.100.0"), `${DIST}/channel-rust-1.100.0.toml`);
  assert.equal(rustManifestUrl("beta-2026-11-14"), `${DIST}/2026-11-14/channel-rust-beta.toml`);
  // Each of these names a manifest that is replaced in place by the next release.
  for (const version of ["stable", "beta", "nightly", "1.100", "beta-2026-11", "1.101.0-beta.2", " 1.100.0"]) {
    assert.throws(() => rustManifestUrl(version), /neither a numbered release nor a dated beta/, version);
  }
});

test("each inventoried toolchain is verified against its own release's manifest", async () => {
  await verifyRustToolchains(
    [
      rustEntry("1.100.0", `${DIST}/channel-rust-1.100.0.toml`, RUST_1_100_0),
      rustEntry("beta-2026-11-14", `${DIST}/2026-11-14/channel-rust-beta.toml`, RUST_BETA),
    ],
    RUST_CONTEXT,
    serveManifests(MANIFESTS),
  );
});

test("a pin moved into the cool-off fails however much of its entry moved with it", async () => {
  // Review B's probe: the version and every pin moved to 1.100.1, published 2026-11-27,
  // with the manifest and its digest left at 1.100.0. The check aged 1.100.0's manifest
  // and passed while every build ran 1.100.1.
  const probes = {
    "the manifest and digest left at the old release": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.0.toml`, RUST_1_100_0),
      /Rust 1\.100\.1 names the manifest \S*channel-rust-1\.100\.0\.toml, but that release's manifest is \S*channel-rust-1\.100\.1\.toml/,
    ],
    "only the digest left at the old release": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.1.toml`, RUST_1_100_0),
      /Rust 1\.100\.1 channel manifest digest mismatch/,
    ],
    "the whole entry moved": [
      rustEntry("1.100.1", `${DIST}/channel-rust-1.100.1.toml`, RUST_1_100_1),
      /rust@1\.100\.1 has not cleared the 14-day cool-off/,
    ],
  };
  for (const [label, [entry, error]] of Object.entries(probes)) {
    await assert.rejects(verifyRustToolchains([entry], RUST_CONTEXT, serveManifests(MANIFESTS)), error, label);
  }
});

test("a manifest that describes another release is refused even when its digest matches", async () => {
  // The digest says the file is the one reviewed, not which release it describes; the
  // manifest's own rustc and date do.
  const cases = {
    "a numbered pin served another release's manifest": [
      "1.100.1",
      RUST_1_100_0,
      /manifest for Rust 1\.100\.1 describes rustc 1\.100\.0 \(0ef1bc386 2026-11-09\)/,
    ],
    "a dated beta served a stable manifest": [
      "beta-2026-11-14",
      channelManifest("2026-11-14", "1.100.0 (0ef1bc386 2026-11-09)"),
      /manifest for Rust beta-2026-11-14 describes rustc 1\.100\.0/,
    ],
    "a dated beta served another day's beta": [
      "beta-2026-11-14",
      channelManifest("2026-11-13", "1.101.0-beta.1 (2b0d35a4e 2026-11-10)"),
      /manifest for Rust beta-2026-11-14 is dated 2026-11-13/,
    ],
    "a manifest without rustc": [
      "1.100.0",
      'manifest-version = "2"\ndate = "2026-11-12"\n\n[pkg.cargo]\nversion = "1.100.0"\n',
      /manifest for Rust 1\.100\.0 names no rustc version/,
    ],
    "a manifest without a date": [
      "1.100.0",
      channelManifest("2026-11-12", "1.100.0 (0ef1bc386 2026-11-09)").replace(/^date = .*\n/m, ""),
      /manifest for Rust 1\.100\.0 has no release date/,
    ],
  };
  for (const [label, [version, text, error]] of Object.entries(cases)) {
    const url = rustManifestUrl(version);
    await assert.rejects(
      verifyRustToolchains([rustEntry(version, url, text)], RUST_CONTEXT, serveManifests({ [url]: text })),
      error,
      label,
    );
  }
});

const CARGO_TOOLS = [{ name: "cargo-semver-checks", version: "0.50.0", files: ["release.yml"] }];

function installStep(command) {
  return `      - name: Install\n        run: ${command}\n`;
}

test("a cargo tool is installed locked at exactly its reviewed version", () => {
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
    "ci.yml": "      - run: cargo test --locked\n",
  });
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml": installStep("cargo +1.100.0 install cargo-semver-checks --locked --version=0.50.0"),
  });
});

test("a comment is not a cargo install, neither refused nor counted", () => {
  // A full-line comment may name any command, at any indentation, without pinning it.
  validateCargoToolPins(CARGO_TOOLS, {
    "release.yml":
      "# Never `cargo install cargo-semver-checks` unpinned: it resolves the newest release.\n" +
      "      # cargo install cargo-deny would need an inventory entry of its own.\n" +
      installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
    "ci.yml": "    # cargo install --locked cargo-semver-checks --version 0.50.0\n",
  });
  // And a commented-out install does not keep an inventoried file's pin alive.
  assert.throws(
    () =>
      validateCargoToolPins(CARGO_TOOLS, {
        "release.yml": "      # - run: cargo install --locked cargo-semver-checks --version 0.50.0\n",
      }),
    /does not install cargo tool cargo-semver-checks@0\.50\.0/,
  );
});

test("an unpinned, unlocked, or uninventoried cargo install fails closed", () => {
  const refused = {
    "no version resolves the newest release": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks") },
      /--locked --version 0\.50\.0/,
    ],
    "another version": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.1") },
      /--locked --version 0\.50\.0/,
    ],
    "a version prefix is not the version": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.5") },
      /--locked --version 0\.50\.0/,
    ],
    "two versions on one line": [
      {
        "release.yml": installStep(
          "cargo install --locked cargo-semver-checks --version 0.50.0 --version 0.51.0",
        ),
      },
      /--locked --version 0\.50\.0/,
    ],
    "without the tool's own lockfile": [
      { "release.yml": installStep("cargo install cargo-semver-checks --version 0.50.0") },
      /--locked --version 0\.50\.0/,
    ],
    "a tool nobody inventoried": [
      {
        "release.yml":
          installStep("cargo install --locked cargo-semver-checks --version 0.50.0") +
          installStep("cargo install --locked cargo-deny --version 0.20.2"),
      },
      /uninventoried cargo install: run: cargo install --locked cargo-deny/,
    ],
    "the reviewed tool in a file it is not inventoried for": [
      {
        "release.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
        "ci.yml": installStep("cargo install --locked cargo-semver-checks --version 0.50.0"),
      },
      /ci\.yml runs an uninventoried cargo install/,
    ],
    "a name that only starts like the tool": [
      { "release.yml": installStep("cargo install --locked cargo-semver-checks-fork --version 0.50.0") },
      /uninventoried cargo install/,
    ],
    "an inventoried file that no longer installs it": [
      { "release.yml": "      - run: cargo semver-checks\n" },
      /does not install cargo tool cargo-semver-checks@0\.50\.0/,
    ],
  };
  for (const [label, [texts, message]] of Object.entries(refused)) {
    assert.throws(() => validateCargoToolPins(CARGO_TOOLS, texts), message, label);
  }
});

const FIRST_PARTY = [
  { ecosystem: "npm", name: "get-tbd", reason: "first-party", approvedBy: "maintainers" },
];

test("a first-party package is exempt from the cool-off by identity, not version", () => {
  // The point of the list: a tbd patch released yesterday passes without anyone
  // authoring a dated exception for that exact version.
  assertAged(
    { ecosystem: "npm", name: "get-tbd", version: "9.9.9", publishedAt: "2026-08-09T00:00:00Z" },
    NOW,
    14,
    [],
    FIRST_PARTY,
  );
});

test("first-party status does not leak to other packages or ecosystems", () => {
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "npm", name: "some-other-tool", version: "1.0.0", publishedAt: "2026-08-09T00:00:00Z" },
        NOW,
        14,
        [],
        FIRST_PARTY,
      ),
    /has not cleared the 14-day cool-off/,
  );
  assert.throws(
    () =>
      assertAged(
        { ecosystem: "cargo", name: "get-tbd", version: "1.0.0", publishedAt: "2026-08-09T00:00:00Z" },
        NOW,
        14,
        [],
        FIRST_PARTY,
      ),
    /has not cleared the 14-day cool-off/,
  );
});

test("first-party never waives a missing publication time", () => {
  // Age is the only thing this list may waive; absent provenance still fails closed.
  assert.throws(
    () => assertAged({ ecosystem: "npm", name: "get-tbd", version: "1.0.0" }, NOW, 14, [], FIRST_PARTY),
    /missing a valid publication time/,
  );
});

test("a first-party entry pinning a version is rejected", () => {
  assert.throws(
    () => validateFirstParty([{ ecosystem: "npm", name: "x", reason: "r", approvedBy: "m", version: "1.0.0" }]),
    /must not pin a version/,
  );
});

test("a first-party entry missing approval is rejected", () => {
  assert.throws(
    () => validateFirstParty([{ ecosystem: "npm", name: "x", reason: "r" }]),
    /firstParty x\.approvedBy must be a non-empty string/,
  );
});
