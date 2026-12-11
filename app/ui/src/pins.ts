// Pin a copy (#26): the core's reasons Pin or Unpin isn't possible, and why
// one wasn't made, in plain words.
import type { PinError, PinFailure } from "./bridge/core";
import { copy } from "./copy";

const words = copy.pin;

/** Why Pin or Unpin isn't possible, in plain words. */
export function pinWords(reason: PinError): string {
  switch (reason.kind) {
    case "notFound":
      return words.notFound;
    case "notSeen":
      return words.notSeen(copy.harness[reason.harness]);
    case "installedBy":
      return words.installedBy;
    case "comesWithPlugin":
      return words.comesWithPlugin(reason.plugin);
    case "notInLibrary":
      return words.notInLibrary;
    case "alreadyPinned":
      return words.alreadyPinned(copy.harness[reason.harness]);
    case "notPinned":
      return words.notPinned(copy.harness[reason.harness]);
    case "notLinked":
      return words.notLinked(copy.harness[reason.harness]);
    case "notNative":
      return words.notNative(copy.harness[reason.harness]);
    case "reachedTwice":
      return words.reachedTwice(copy.harness[reason.harness], reason.through.length);
    case "openCodeKeysByName":
      return words.openCodeKeysByName;
    case "openCodeReadsClaudeFolder":
      return words.openCodeReadsClaudeFolder;
    case "sharedFolder":
      return words.sharedFolder(copy.harness[reason.harness], reason.folder.shown);
    case "inTheWay":
      return words.inTheWay(reason.place.shown);
    case "nestedSkills":
      return words.nestedSkills(copy.check.list(reason.nested));
    case "libraryGone":
      return words.libraryGone(reason.folder.shown);
    case "unreadable":
      return words.unreadable(reason.file);
    case "notReplaced":
      return words.notReplaced(copy.harness[reason.harness]);
    case "libraryThere":
      return words.libraryThere(copy.harness[reason.harness]);
    case "dataFolderOnAnotherDrive":
      return words.dataFolderOnAnotherDrive(reason.dataFolder.shown);
  }
}

/** Why a Pin or Unpin wasn't made, for the toast. */
export function pinFailureWords(failure: PinFailure): string {
  switch (failure.kind) {
    case "refused":
      return copy.change.failed(pinWords(failure.reason));
    case "changed-outside":
      return words.changedOutside(failure.file);
    case "library-changed":
      return words.libraryChanged(failure.folder);
    case "other":
      return copy.change.failed(failure.message);
    case "desktop-only":
      return words.desktopOnly;
  }
}
