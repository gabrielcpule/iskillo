// Queries that are addresses: a link, a git remote, a path on this computer
// (`/home/…`, `~/…`, `./…`, `C:\…`, `\\server\…`). The same rule as
// iskillo-core's `search::address`: an address is never searched for (a
// private repository's name, a folder or a user name would leave the
// computer). One naming a GitHub repository opens that repository's Safety
// Check, its link rebuilt from its parts (no `?token=…` kept); any other can't
// be checked.

/** `user@host:path`, as git writes an SSH remote. */
const SCP_LIKE = /^[^\s/@]+@[^\s/:]+:/;
/** A host followed by a path of at least two parts (`gitlab.com/owner/repo`); `io.github.acme/pdf` is a search. */
const HOST_AND_PATH = /^(www\.)?([a-z0-9-]+\.)+[a-z]{2,}(:[0-9]+)?\/[^/]+\//i;
/** `C:\` or `C:/`, a Windows drive. */
const DRIVE = /^[A-Za-z]:[\\/]/;
const OWNER = /^[A-Za-z0-9-]+$/;
const REPO = /^[A-Za-z0-9._-]+$/;
/** A folder or ref name: not `.`/`..`, no `\ : ? # %` or control characters. */
const SEGMENT = /^(?!\.{1,2}$)[^\\:?#%\u0000-\u001f\u007f]+$/;

export type Address = { kind: "github"; link: string } | { kind: "notCheckable" };

/** `null` when `query` is a search. */
export function readAddress(query: string): Address | null {
  const words = query.trim().split(/\s+/).filter(Boolean);
  if (!words.some(isAddress)) return null;
  if (words.length !== 1) return { kind: "notCheckable" };
  const link = githubLink(words[0]);
  return link ? { kind: "github", link } : { kind: "notCheckable" };
}

function isAddress(word: string): boolean {
  const lower = word.toLowerCase();
  return (
    word.includes("://") ||
    lower.startsWith("git@") ||
    // A path on this computer or a network share.
    ["/", "~", "./", "../"].some((start) => word.startsWith(start)) ||
    word.includes("\\") ||
    DRIVE.test(word) ||
    // Anything on github.com, even a part of an address.
    lower.startsWith("github.com") ||
    lower.startsWith("www.github.com") ||
    SCP_LIKE.test(word) ||
    HOST_AND_PATH.test(word)
  );
}

/** A repository, folder or commit link rebuilt from its parts; any other address on github.com as its repository's link. */
function githubLink(word: string): string | null {
  const lower = word.toLowerCase();
  let rest: string | null = null;
  let asIs = false;
  for (const prefix of ["git@github.com:", "ssh://git@github.com/"]) {
    if (lower.startsWith(prefix)) rest = word.slice(prefix.length);
  }
  if (rest === null) {
    const scheme = word.indexOf("://");
    if (scheme >= 0 && !/^https?:\/\//i.test(word)) return null;
    const noScheme = (scheme >= 0 ? word.slice(scheme + 3) : word).replace(/^www\./i, "");
    if (!noScheme.toLowerCase().startsWith("github.com/")) return null;
    rest = noScheme.slice("github.com/".length);
    asIs = true;
  }
  const path = rest.split(/[?#]/)[0];
  const parts = path.split("/").filter(Boolean);
  if (parts.length < 2) return null;
  const owner = parts[0];
  const repo = parts[1].replace(/\.git$/i, "");
  if (!OWNER.test(owner) || !REPO.test(repo) || repo === "." || repo === "..") return null;
  const tail = parts.slice(2);
  const repository = `https://github.com/${owner}/${repo}`;
  if (!asIs || !tail.every((p) => SEGMENT.test(p))) return repository;
  if (tail[0] === "tree" && tail.length >= 2) return `${repository}/tree/${tail.slice(1).join("/")}`;
  if (tail[0] === "commit" && tail.length === 2) return `${repository}/tree/${tail[1]}`;
  return repository;
}
