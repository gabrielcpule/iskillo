import { useState } from "react";
import type { ItemUpdate } from "../bridge/core";
import { copy } from "../copy";
import { ReviewUpdateDialog } from "../dialogs/ReviewUpdateDialog";
import { updateName, useItemUpdates } from "../itemUpdates";
import { hrefForItem } from "../routes";
import { PageFrame } from "../shell/PageFrame";

const words = copy.itemUpdates;

/**
 * Updates (v0.1, a simple list): what the last Item Update check found, with
 * "Check now". Items with an update available, each with "Review update"
 * (the v0.2 placeholder and a link to its source); then the plugins Claude
 * Code keeps up to date by itself. Items that couldn't be checked are only
 * counted, never called up to date. Nothing here applies an update.
 */
export function UpdatesPage() {
  const [loaded, checkNow] = useItemUpdates();
  const [reviewing, setReviewing] = useState<ItemUpdate | null>(null);
  const found = loaded.state === "found" ? loaded : null;
  const items = found?.updates?.items ?? [];
  const available = items.filter((u) => u.state.state === "available");
  const auto = items.filter((u) => u.state.state === "auto-updates");
  const unknown = items.filter((u) => u.state.state === "unknown").length;

  return (
    <PageFrame title={copy.nav.updates} lede={copy.pages.updates.lede}>
      {loaded.state === "loading" && (
        <p className="muted" role="status">
          {words.loading}
        </p>
      )}
      {loaded.state === "outside-desktop-app" && <p className="muted">{words.outsideDesktopApp}</p>}
      {found && (
        <div className="updates">
          <div className="updates-bar">
            <p className="muted" role="status">
              {found.checking ? words.checking : found.updates ? words.checkedAt(copy.detail.date(found.updates.checkedAt)) : words.neverChecked}
            </p>
            <button type="button" className="btn" onClick={checkNow} disabled={found.checking}>
              {words.checkNow}
            </button>
          </div>
          {found.failure && (
            <p className="updates-failed" role="alert">
              {words.checkFailed(found.failure)}
            </p>
          )}
          {found.updates && (
            <>
              <section aria-labelledby="updates-available-h">
                <h2 id="updates-available-h" className="updates-h">
                  {words.availableHeading}
                </h2>
                {available.length === 0 ? (
                  <p className="updates-empty">{words.noneAvailable}</p>
                ) : (
                  <ul className="updates-list">
                    {available.map((update) => (
                      <Row key={key(update)} update={update} onReview={() => setReviewing(update)} />
                    ))}
                  </ul>
                )}
              </section>
              {auto.length > 0 && (
                <section aria-labelledby="updates-auto-h">
                  <h2 id="updates-auto-h" className="updates-h">
                    {words.autoHeading}
                  </h2>
                  <p className="muted">{words.autoLede}</p>
                  <ul className="updates-list">
                    {auto.map((update) => (
                      <Row key={key(update)} update={update} />
                    ))}
                  </ul>
                </section>
              )}
              {unknown > 0 && <p className="muted">{words.unknown(unknown)}</p>}
            </>
          )}
          <p className="muted updates-scope">{words.scope}</p>
        </div>
      )}
      {reviewing && <ReviewUpdateDialog name={updateName(reviewing)} version={reviewing.item.kind === "plugin" && reviewing.state.state === "available" ? reviewing.state.latest : null} link={reviewing.link} onClose={() => setReviewing(null)} />}
    </PageFrame>
  );
}

function key(update: ItemUpdate): string {
  return update.item.kind === "skill" ? `skill:${update.item.name}` : `plugin:${update.item.key}`;
}

function Row({ update, onReview }: { update: ItemUpdate; onReview?: () => void }) {
  const name = updateName(update);
  // A skill opens its page; a plugin's own row has no page yet.
  const page = update.itemIds?.find((id) => !id.startsWith("claude:"));
  const from = update.item.kind === "skill" ? update.item.repository : update.item.key.slice(update.item.key.lastIndexOf("@") + 1);
  const facts = [update.item.kind === "skill" ? words.skill : words.plugin, words.from(from), update.item.kind === "plugin" && update.state.state === "available" ? words.newVersion(update.state.latest) : null, update.pinned?.length ? words.pinned(copy.check.list(update.pinned.map((h) => copy.harness[h]))) : null].filter(Boolean).join(" · ");
  return (
    <li className="updates-row">
      <div className="updates-what">
        <div className="updates-name">{page && update.item.kind === "skill" ? <a href={hrefForItem(page)}>{name}</a> : name}</div>
        <div className="updates-facts">{facts}</div>
      </div>
      {onReview ? (
        <button type="button" className="btn btn-primary" onClick={onReview} aria-label={words.reviewLabel(name)}>
          {words.review}
        </button>
      ) : (
        <span className="updates-auto">{words.autoUpdates}</span>
      )}
    </li>
  );
}
