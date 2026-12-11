// Every word the UI shows, in English. Components never hold their own text:
// they read it from `copy` (see ./index.ts). A translation is another object
// of type `Copy`. Text that needs values is a function, so each language can
// order the words its own way.
//
// Voice: plain and lower-case for common nouns ("skills", "AI tools"); the
// glossary's capitalised terms stay in code and docs. "Harness" is shown as
// "AI tool". Paths, when shown, are secondary text.

/** "A", "A and B", "A, B and C". */
function listOf(items: string[]): string {
  return items.length <= 1 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items[items.length - 1]}`;
}

export const en = {
  app: {
    name: "iskillo",
    skipToContent: "Skip to content",
    railLabel: "Main",
    railFoot: "Every change is backed up.",
    pageTitle: (page: string) => `${page} – iskillo`,
  },

  nav: {
    home: "Home",
    setup: "My setup",
    add: "Search and add",
    updates: "Updates",
    activity: "Activity",
    settings: "Settings",
  },

  tools: {
    heading: "What each AI tool loads",
    columns: {
      tool: "AI tool",
      skills: "Skills",
      mcp: "MCP servers",
      plugins: "Plugins",
    },
    version: (version: string) => `Version ${version}`,
    versionUnknown: "Version unknown",
    notInstalled: "Not installed",
    howToInstall: (tool: string) => `How to install ${tool}`,
    notCountedYet: "Not counted yet",
    onCount: (on: number, of: number) => `${on} of ${of} on`,
    none: "None",
    managedElsewhere: (n: number) => `${n} managed elsewhere`,
    seenTwice: (n: number) => `${n} seen twice`,
    seenTwiceWhy: (tool: string) => `${tool} finds these skills in more than one folder. Check my setup shows how to make each one show up once.`,
    notSupportedYet: (names: string[]) =>
      `${new Intl.ListFormat("en", { type: "conjunction" }).format(names)} ${names.length === 1 ? "is" : "are"} installed but not supported yet.`,
    loading: "Looking at your AI tools…",
    outsideDesktopApp: "Your AI tools show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't look at your AI tools: ${reason}`,
  },

  setup: {
    where: "Where",
    whereLabel: "Where settings apply",
    everywhere: "Everywhere",
    everywhereSub: "Global settings for each AI tool",
    everywhereLede: "What each AI tool loads in every folder, unless a project says otherwise.",
    projects: "Projects",
    noProjects: "No projects yet. Folders you use Claude Code, Codex or OpenCode in show up here.",
    missingHidden: (n: number) => `${n} missing ${n === 1 ? "folder" : "folders"} hidden`,
    pin: (project: string) => `Pin ${project}`,
    unpin: (project: string) => `Unpin ${project}`,
    pinned: "Pinned",
    worktreesOf: (project: string) => `Worktrees of ${project}`,
    follows: (project: string) => `follows ${project}`,
    projectsFailed: (reason: string) => `Couldn't list your projects: ${reason}`,
    addProject: "Add a project folder",
    addProjectTitle: "Add a project folder",
    addProjectField: "Folder",
    addProjectHint: "The folder's full path, like /home/you/code/my-app. Only iskillo remembers it; your AI tools' settings don't change.",
    addProjectSubmit: "Add folder",
    addProjectCancel: "Cancel",
    addProjectFailed: (reason: string) => `Couldn't add it: ${reason}`,
    projectLede: "Changes here apply only in this project.",
    // The one legend line in a project view: only exceptions carry text.
    legend: "An outlined switch follows your Everywhere setting. Only this project's own settings are labelled.",
    codexNotice: "Codex turns a skill on or off everywhere, so its column follows your Everywhere setting, apart from this project's own skills.",
    opencodeNotice: "OpenCode has no Just me setting for a project: OpenCode changes here are saved in the project's files and shared via git.",
    inheritedLabel: (item: string, tool: string) => `${item} in ${tool}, from Everywhere`,
    sharing: {
      justMe: "Just me",
      sharedViaGit: "Shared via git",
    },
    sharingTitle: {
      justMe: "Saved only for you. Teammates don't get it.",
      sharedViaGit: "Saved in the project's files. Teammates get it through git.",
    },
    useEverywhere: "Use Everywhere setting",
    useEverywhereLabel: (item: string, tool: string) => `Use Everywhere setting for ${item} in ${tool}`,
    notPossible: {
      codexSwitchesAreEverywhere: (tool: string) => `${tool} can't turn this on or off for one project; it follows Everywhere`,
      codexProjectNotTrusted: (tool: string) => `${tool} only reads this project's settings once you trust the project in ${tool}`,
      openCodeOffElsewhere: (tool: string) => `Another ${tool} setting turns this off; adding its name here could install a package of that name`,
      codexPluginsOff: (tool: string) => `Plugins are turned off altogether in ${tool}'s settings`,
      organization: () => "Your organization's settings decide this",
      openCodeIdUnknown: (tool: string) => `${tool} turns plugins off by an id set in their code, and iskillo can't read this one's`,
      codexRemotePlugin: (tool: string) => `Installed from your ChatGPT account, which turns it on and off in ${tool}`,
      claudeCodeListing: (tool: string) => `${tool}'s own setting lists this another way, which iskillo leaves as it is. Change it with /skills in ${tool}`,
    },
    // How Claude Code lists a skill that's on but not in full, beside its switch.
    listing: {
      nameOnly: "Name only",
      userInvocableOnly: "Only when you ask",
    },
    listingDetail: {
      nameOnly: (tool: string) => `${tool} shows Claude its name but not its description`,
      userInvocableOnly: (tool: string) => `Hidden from Claude; you can still run it from ${tool}'s / menu`,
    },
    // What a screen reader hears for a listing: its name, then its detail.
    listingSpoken: (listing: string, detail: string) => `${listing}: ${detail}`,
    tabsLabel: "Kinds of things",
    tabs: {
      skills: "Skills",
      mcp: "MCP servers",
      plugins: "Plugins",
      bundles: "Bundles",
    },
    columns: {
      name: "Name",
      notes: "Notes",
    },
    switchHint: "Each change saves a backup first, and you can undo it in Activity.",
    source: {
      npxSkills: (repository: string) => repository,
      npxSkillsDetail: "Added with npx skills",
      library: "Skills library",
      libraryDetail: "No record of where these came from",
      orchestra: "Orchestra",
      orchestraDetail: "Added by Orchestra",
      folder: "Folders you added",
      folderDetail: "Plain folders",
      plugin: (plugin: string) => `${plugin} plugin`,
      pluginDetail: "They come with the plugin, which turns them on and off",
      project: (folder: string) => `This project's ${folder}`,
      projectDetail: "In the project's files, so teammates get them through git",
    },
    groupCount: (on: number, of: number) => `${on} of ${of} on`,
    groupItems: (n: number) => `${n} ${n === 1 ? "skill" : "skills"}`,
    showGroup: (group: string) => `Show the skills in ${group}`,
    managedElsewhere: "Managed elsewhere",
    on: "On",
    off: "Off",
    switchLabel: (item: string, tool: string) => `${item} in ${tool}`,
    comesWithPlugin: (plugin: string) => `Comes with the ${plugin} plugin`,
    // A frozen copy of a library skill (#26); its page has Unpin under Advanced (#82).
    pinnedCopy: (tools: string) => `Pinned copy for ${tools}`,
    // In a project: a pin is set Everywhere only (#82), so a pinned skill's cell says so and links to its page, where Unpin
    // (or, once its library skill is uninstalled, Remove the copy) is.
    pinnedEverywhere: "Pinned Everywhere",
    pinnedEverywhereCopy: (item: string, tool: string) => `Pinned Everywhere: ${item} in ${tool}. Open its page to unpin it.`,
    pinnedEverywhereCopyWhy: "This frozen copy is used in every project. You can still turn it on or off here; unpin it on the skill's page.",
    pinnedEverywhereGone: (item: string, tool: string) => `Pinned Everywhere: ${item} in ${tool}. Open its page to remove the copy.`,
    pinnedEverywhereGoneWhy: "Its library skill is gone. Remove the copy on the skill's page.",
    pinnedEverywhereLibrary: (item: string, tool: string) => `Pinned Everywhere: ${tool} uses a copy of ${item}. Open its page to unpin it.`,
    pinnedEverywhereLibraryWhy: "A pin is the same in every project, so it can't be set or changed for one. Unpin it on the skill's page.",
    notSeen: (tool: string) => `${tool} doesn't load this`,
    // Why an AI tool can't see a skill, for its dash and the row's note.
    unseen: {
      orchestraFolder: (tool: string) => `${tool} can't see Orchestra's folder`,
      plugin: (tool: string, owner: string) => `${tool} can't use ${owner} plugins`,
      onlyIn: (tool: string, folder: string) => `Only in ${folder}, which ${tool} doesn't read`,
      pinned: (tool: string, copy: string) => `${tool} uses a pinned copy instead, at ${copy}`,
    },
    empty: "No skills found. Skills you add with npx skills, Orchestra or a plugin show up here.",
    loading: "Reading your skills…",
    outsideDesktopApp: "Your skills show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read your skills: ${reason}`,
    problemsHeading: "Couldn't read everything",
    danglingLink: (link: string) => `${link} points to a folder that's gone.`,
    unreadableFile: (file: string) => `${file} couldn't be read.`,
    // A pin whose copy is gone (#26); its page offers Pin again and Forget this pin.
    pinnedCopyReplaced: (skill: string, tool: string, copy: string) => `npx skills replaced the copy of ${skill} pinned for ${tool} (${copy}) with its link to your library again. Open ${skill} to pin it again or forget the pin.`,
    pinnedCopyGone: (skill: string, tool: string, copy: string) => `The copy of ${skill} pinned for ${tool} (${copy}) is gone. Open ${skill} to pin it again or forget the pin.`,
    // Search and filters above the skills table.
    filters: {
      label: "Filter skills",
      search: "Search skills",
      searchPlaceholder: (n: number) => `Search ${n} ${n === 1 ? "skill" : "skills"}`,
      status: "On or off",
      all: "All",
      on: "On in an AI tool",
      off: "Off in every AI tool",
      source: "Source",
      anySource: "Any source",
      tool: "AI tool",
      anyTool: "All AI tools",
      changedHere: "Changed in this project",
      hasFindings: "Has findings",
      shown: (n: number, of: number) => `Showing ${n} of ${of} ${of === 1 ? "skill" : "skills"}`,
      noMatch: "Nothing matches these filters.",
      clear: "Clear filters",
    },
  },

  // Changing many skills at once: the selection bar and the group switches.
  bulk: {
    selectColumn: "Select",
    selectRow: (item: string) => `Select ${item}`,
    selectGroup: (group: string) => `Select every skill shown in ${group}`,
    barLabel: "Change the selected skills",
    selected: (n: number) => `${n} selected`,
    tool: "In",
    turnOn: "Turn on",
    turnOff: "Turn off",
    clear: "Clear selection",
    // The group switch: every skill shown in a group, for one AI tool.
    // Holds the visible "x of y on"; the button's pressed state says on, off or mixed.
    groupLabel: (n: number, group: string, tool: string, on: number) => `All ${n} shown in ${group} for ${tool}: ${on} of ${n} on`,
    groupDialog: (group: string, tool: string) => `Change ${group} in ${tool}`,
    mixed: (group: string, tool: string, where: string, on: number, off: number) => `${group} in ${tool}, ${where}: ${on} on, ${off} off.`,
    turnOnOthers: (n: number) => `Turn on the other ${n}`,
    turnOffAll: (n: number) => `Turn off the ${n} that ${n === 1 ? "is" : "are"} on`,
    everywhere: "everywhere",
    inProject: (project: string) => `in ${project}`,
    working: "Working out what changes…",
    // The confirmation, with the count the core worked out.
    dialogTitle: (on: boolean) => `Turn ${on ? "on" : "off"} skills`,
    question: (on: boolean, n: number, tools: string, where: string) => `Turn ${on ? "on" : "off"} ${n} ${n === 1 ? "skill" : "skills"} in ${tools} ${where}?`,
    confirm: (on: boolean, n: number) => `Turn ${on ? "on" : "off"} ${n}`,
    cancel: "Cancel",
    already: (n: number, on: boolean) => `${n} ${n === 1 ? "is" : "are"} already ${on ? "on" : "off"}.`,
    skippedHeading: (n: number) => `${n} can't be changed here, so ${n === 1 ? "it stays" : "they stay"} as ${n === 1 ? "it is" : "they are"}:`,
    skippedItem: (item: string, tool: string) => `${item} in ${tool}`,
    skippedMore: (n: number) => `and ${n} more`,
    shared: (files: string, n: number) => `This changes ${files}, which ${n === 1 ? "is" : "are"} shared with your team through git: teammates get the change once it's committed.`,
    nothing: (on: boolean) => `Nothing to change: every one is ${on ? "on" : "off"} already or can't be changed here.`,
    undoNote: "You can undo it right after, or later in Activity.",
    // Skills not asked for that the change switches too (an AI tool knows them by the same name).
    also: (on: boolean, skills: string, n: number, tool: string, project: string | null) =>
      `Also turns ${on ? "on" : "off"} ${skills} in ${tool}${project ? ` in ${project}` : ""}: ${tool} knows ${n === 1 ? "it" : "them"} by the same name as a skill you picked.`,
    saveShared: "Save these shared via git instead",
    planFailed: (reason: string) => `Couldn't work out the change. ${reason}`,
  },

  // The MCP servers tab in My setup.
  mcp: {
    empty: "No MCP servers found. Servers you add to Claude Code, Codex or OpenCode show up here.",
    groupItems: (n: number) => `${n} ${n === 1 ? "server" : "servers"}`,
    source: {
      settings: "Your settings",
      settingsDetail: "In each AI tool's own settings, so they're there in every folder",
      projectJustMe: "This project, just for you",
      projectJustMeDetail: "Only you get these, only in this project",
      projectShared: "This project, shared via git",
      projectSharedDetail: "In the project's files, so teammates get them through git",
      plugin: (plugin: string) => `${plugin} plugin`,
      pluginDetail: "They come with the plugin, which turns them on and off",
      claudeAi: "Your claude.ai account",
      claudeAiDetail: "Connectors from claude.ai/customize/connectors",
      organization: "Your organization",
      organizationDetail: "Set up for everyone by your organization",
    },
    // How a server runs, in plain words. Secret values are never shown.
    runs: (command: string) => `Runs ${command}`,
    talksTo: (url: string) => `Talks to ${url}`,
    sse: "older server-sent events",
    given: (names: string) => `given ${names}`,
    sends: (names: string) => `sends ${names}`,
    tokenFrom: (name: string) => `token from $${name}`,
    needsSetup: "Needs setup",
    needsSetupWhy: (variables: string[]) =>
      `Reads ${variables.join(", ")} from your environment. If ${variables.length === 1 ? "it isn't" : "they aren't"} set, set ${variables.length === 1 ? "it" : "them"} in your shell profile or system settings, then restart the AI tool.`,
    hidden: "values hidden",
    unknown: "Set up in your claude.ai account",
    managedBy: {
      plugin: (plugin: string) => `Comes with the ${plugin} plugin`,
      claudeAiAccount: "From your claude.ai account",
      organization: "From your organization",
    },
    notPossible: {
      claudeCodeTurnsOffPerProject: (tool: string) => `${tool} turns MCP servers off one project at a time. Pick a project to turn it off there.`,
      claudeCodeOffInYourSettings: (tool: string) => `Turned off for every project in your ${tool} settings`,
      openCodeWouldCopyTheServer: (tool: string) => `${tool} could only turn this off here by copying the whole server, keys included, into the project's shared file`,
      codexProjectNotTrusted: (tool: string) => `${tool} ignores this project's settings until you trust the project`,
    },
    // The same reasons, short, for the Notes column.
    notPossibleShort: {
      claudeCodeTurnsOffPerProject: (tool: string) => `${tool}: per project only`,
      claudeCodeOffInYourSettings: (tool: string) => `${tool}: off in your settings`,
      openCodeWouldCopyTheServer: (tool: string) => `${tool}: everywhere only`,
      codexProjectNotTrusted: (tool: string) => `${tool}: project not trusted`,
    },
    notSetUp: (tool: string) => `Not set up in ${tool}`,
    legend: "Secret values, such as keys and tokens, are never shown.",
  },

  // When a change reaches each AI tool.
  takesEffect: {
    claude: "Takes effect in new Claude Code sessions.",
    codex: "Restart Codex to pick this up.",
    // OpenCode's background service holds its settings until they're reloaded.
    opencode: "Takes effect once OpenCode reloads its settings: run opencode reload.",
  },

  // When a plugin change reaches each AI tool.
  pluginTakesEffect: {
    // https://code.claude.com/docs/en/plugins/loading
    claude: "Takes effect in new Claude Code sessions, or after /reload-plugins.",
    codex: "Restart Codex to pick this up.",
    opencode: "Restart OpenCode to pick this up.",
  },

  // The Plugins tab in My setup.
  plugins: {
    loading: "Reading your plugins…",
    outsideDesktopApp: "Your plugins show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read your plugins: ${reason}`,
    empty: "No plugins found. Plugins you add in Claude Code, Codex or OpenCode show up here.",
    hint: "Turning a plugin off uses the AI tool's own switch. Nothing is uninstalled, and you can undo it in Activity.",
    hooksNotice: "Some plugins run commands (hooks) when they're on. iskillo shows hooks but doesn't manage them yet.",
    group: (marketplace: string) => marketplace,
    groupDetail: (tool: string) => `${tool} plugins`,
    groupItems: (n: number) => `${n} ${n === 1 ? "plugin" : "plugins"}`,
    marketplaces: {
      npm: "npm packages",
      files: "Plugin files",
    } as Record<string, string>,
    version: (version: string) => `v${version}`,
    parts: {
      skills: (n: number) => `${n} ${n === 1 ? "skill" : "skills"}`,
      mcpServers: (n: number) => `${n} ${n === 1 ? "MCP server" : "MCP servers"}`,
      commands: (n: number) => `${n} ${n === 1 ? "command" : "commands"}`,
      agents: (n: number) => `${n} ${n === 1 ? "agent" : "agents"}`,
      hooks: (n: number) => `${n} ${n === 1 ? "hook" : "hooks"}`,
    },
    nothingListed: "No skills, servers or commands",
    hooks: (events: string) => `Runs commands on ${events} · managed outside iskillo`,
    opencodeCode: "Code that runs inside OpenCode",
    installedFor: (project: string) => `Installed for ${project} only`,
    installedJustMe: (project: string) => `Installed just for you in ${project}`,
    noSwitch: {
      codexRemotePlugin: "Managed elsewhere: your ChatGPT account turns it on and off",
      openCodeOffElsewhere: "No switch: another OpenCode setting turns it off, and adding its name could install a package of that name",
      codexPluginsOff: "No switch: plugins are turned off altogether in Codex's settings",
      organization: "Managed elsewhere: your organization's settings decide this",
      openCodeIdUnknown: "No switch: OpenCode turns plugins off by an id set in their code, and iskillo can't read this one's",
    },
    unknown: "Unknown",
    unknownLabel: (plugin: string, tool: string) => `Whether ${plugin} is on in ${tool} isn't known`,
    unknownWhy: "An OpenCode setting may or may not turn this one off",
    otherTool: (tool: string, owner: string) => `A ${owner} plugin; ${tool} doesn't load it`,
  },

  // The Bundles tab in My setup: one card per tool, listing its parts.
  bundles: {
    loading: "Reading your setup…",
    outsideDesktopApp: "Bundles show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read your setup: ${reason}`,
    empty: "No bundles found. Tools such as headroom, RTK, graphify and caveman show up here as one card when they're installed.",
    hint: "A bundle is one tool made of several parts. Turn skills, MCP servers and plugins on or off here; the other parts are managed outside iskillo.",
    partsLabel: (bundle: string) => `Parts of ${bundle}`,
    known: (repository: string) => `Recognised from its repository, ${repository}`,
    guessed: {
      pluginWithProgramAndHooks: "Guessed: a plugin that brings its own program and hooks",
      includeAndProgram: "Guessed: an instruction file includes a file named like a program on this computer",
    },
    kind: {
      program: "Program",
      plugin: "Plugin",
      skill: "Skill",
      mcpServer: "MCP server",
      hook: "Hook",
      instructions: "Instruction line",
    },
    program: (name: string) => `${name} program`,
    programAt: (path: string) => `Found at ${path}`,
    hook: (event: string | null, tool: string) => (event ? `Runs a command on ${event} in ${tool}` : `Runs a command in ${tool}`),
    hookFromPlugin: (plugin: string) => `Comes with the ${plugin} plugin, which turns it on and off`,
    hookIn: (file: string) => `In ${file}`,
    /** A switch's name when the card has two parts of that name: where this one is. */
    partFrom: (name: string, place: string) => `${name} (${place})`,
    include: (file: string) => `@${file} line`,
    section: (heading: string) => `${heading} section`,
    lineIn: (file: string) => `In ${file}`,
    plugin: (name: string, tool: string) => `${name} plugin for ${tool}`,
    managedOutside: "Managed outside iskillo",
    pluginSwitch: (name: string) => `${name} plugin`,
    mcpSwitch: (name: string) => `${name} MCP server`,
    notSeen: (tool: string) => `${tool} doesn't load it`,
    managedByPlugin: "Comes with a plugin, which turns it on and off",
  },

  // What a change did, in the past tense, for the toast and Activity.
  change: {
    turned: (on: boolean, item: string, tool: string) => `Turned ${on ? "on" : "off"} ${item} in ${tool}.`,
    turnedEverywhere: (on: boolean, item: string, tool: string) => `Turned ${on ? "on" : "off"} ${item} in ${tool} everywhere.`,
    undone: (on: boolean, item: string, tool: string) => `Undone: ${item} is ${on ? "on" : "off"} again in ${tool}.`,
    turnedIn: (on: boolean, item: string, tool: string, project: string) => `Turned ${on ? "on" : "off"} ${item} in ${tool} in ${project}.`,
    usedEverywhere: (item: string, tool: string, project: string) => `${item} in ${tool} follows your Everywhere setting in ${project} again.`,
    setForProject: (item: string, tool: string, project: string) => `${project}'s own setting for ${item} in ${tool} is back.`,
    undoneIn: (item: string, tool: string, project: string) => `Undone: ${item} in ${tool} is as it was in ${project}.`,
    // One change to many skills (a setup fix), summed up.
    turnedMany: (on: boolean, n: number, tools: string, everywhere: boolean) => `Turned ${on ? "on" : "off"} ${n} skills in ${tools}${everywhere ? " everywhere" : ""}.`,
    undoneMany: (on: boolean, n: number, tools: string) => `Undone: ${n} skills are ${on ? "on" : "off"} again in ${tools}.`,
    turnedManyIn: (on: boolean, n: number, tools: string, project: string) => `Turned ${on ? "on" : "off"} ${n} skills in ${tools} in ${project}.`,
    undoneManyIn: (n: number, tools: string, project: string) => `Undone: ${n} skills in ${tools} are as they were in ${project}.`,
    // A bulk change: the setup changed between showing the change and making it.
    changedSinceShown: "What was shown is out of date, so nothing was written. Here's the current state; look again and retry if you still want the change.",
    nothingToChange: "There's nothing left to change.",
    justMeNote: "Just me: teammates don't get it.",
    sharedNote: "Shared via git: teammates get it once the project's files are committed.",
    opencodeSharedNote: "OpenCode has no Just me setting, so this is shared via git.",
    failed: (reason: string) => `Couldn't change that. ${reason}`,
    // A file changed outside iskillo (another installer, a hand edit) after the change was planned.
    changedOutside: (tool: string | null, file: string) =>
      `${tool ? `${tool}'s settings` : file} changed outside iskillo, so nothing was written. Here's the current state. Try again if you still want the change.`,
    undoFailed: (reason: string) => `Couldn't undo that. ${reason}`,
    installed: (item: string, project: string | null) => `Installed ${item}${project ? ` for ${project}` : ""}.`,
    installUnfinished: (item: string) => `Started installing ${item}, but iskillo stopped before it finished. Undo puts everything back.`,
    uninstalled: (item: string) => `Uninstalled ${item} from your library and every AI tool.`,
    // Pin a copy (#26).
    pinned: (item: string, tool: string) => `Pinned a copy of ${item} for ${tool}.`,
    forgotPin: (item: string, tool: string) => `Forgot the pin of ${item} for ${tool}.`,
    forgetPinUndone: (item: string, tool: string) => `Undone: the pin of ${item} for ${tool} is remembered again.`,
    rememberPinUndone: (item: string, tool: string) => `Undone: the pin of ${item} for ${tool} is forgotten again.`,
    // Forgetting a Codex pin also takes away the setting that kept the library's copy off there (#82).
    forgotPinBackOn: (item: string, tool: string) => `Forgot the pin of ${item} for ${tool}. ${tool} uses your library's ${item} again.`,
    // A pinned copy left after its skill was uninstalled (#82).
    removedPinnedCopy: (item: string, tool: string) => `Removed the copy of ${item} pinned for ${tool}. iskillo keeps it, so you can undo this.`,
    removePinnedCopyUndone: (item: string, tool: string) => `Undone: the copy of ${item} pinned for ${tool} is back, and every file is as it was.`,
    unpinned: (item: string, tool: string) => `Unpinned ${item}. ${tool} follows your library again.`,
    pinUndone: (item: string, tool: string) => `Undone: ${tool} follows your library's ${item} again, and every file is as it was.`,
    unpinUndone: (item: string, tool: string) => `Undone: ${item} is pinned for ${tool} again, and every file is as it was.`,
    uninstallUndone: (item: string) => `Undone: ${item} is back in your library, and every file is as it was.`,
    uninstallUnfinished: (item: string) => `Started uninstalling ${item}, but iskillo stopped before it finished. Undo puts everything back.`,
    // Any other change iskillo stopped partway through (closed, or the computer turned off); `what` is the change in the past tense.
    unfinished: (what: string) => `Didn't finish: ${what} iskillo stopped partway. Undo puts back what it changed.`,
    // iskillo stopped partway through undoing this change.
    undoUnfinished: "The undo stopped partway. Undo again to finish it.",
    installUndone: (item: string) => `Undone: ${item} is uninstalled, and every file is as it was.`,
    // Fix duplicates (links in OpenCode's own skills folder).
    duplicatesFixed: (unlinked: number, linked: number) =>
      `Fixed duplicates in OpenCode: ${[unlinked > 0 ? `removed ${unlinked} extra ${unlinked === 1 ? "link" : "links"}` : "", linked > 0 ? `linked in ${linked} ${linked === 1 ? "skill" : "skills"}` : ""].filter(Boolean).join(", ")}.`,
    duplicatesUndone: "Undone: OpenCode's skills folder is as it was.",
    // A Just-me change, but the project's settings.local.json is committed to git, so it would reach the team.
    sharedThroughGit: "This project's settings.local.json is shared through git, so it can't hold a Just-me setting.",
    // It removed a key the AI tool also reads for skills in folders iskillo doesn't look in.
    mayReachUnseen: (tool: string, key: string) =>
      `${tool} also reads “${key}” for skills in folders iskillo doesn't look in (a project it doesn't know, or a subfolder's .claude/skills); removing it reaches those too.`,
    // A switch that would also switch other skills the AI tool knows by the same name.
    sameName: (tool: string, skill: string, others: string, count: number, on: boolean) =>
      `${tool} knows ${others} by the same name as ${skill}, so turning ${skill} ${on ? "on" : "off"} would turn ${count === 1 ? "it" : "them"} ${on ? "on" : "off"} too. Nothing was written. Rename one of the skill folders first.`,
    // Claude Code's own "name only" / "only when you ask" value, which iskillo never overwrites.
    setInClaudeCode: (skill: string, listing: string, file: string) =>
      `${skill} is set to “${listing}” in ${file}, a Claude Code setting iskillo leaves as it is. Change it with /skills in Claude Code.`,
    setByOrganization: (skill: string, tool: string) => `Your organization's settings decide whether ${skill} is on in ${tool}, so it can't be changed here.`,
    saveShared: "Save shared via git instead",
    // A Just-me change written to the one file the whole repository reads (a subfolder project, or a worktree).
    npxSkillsReplacesPin: (tool: string) => `npx skills update and npx skills remove replace a copy pinned for ${tool} with its link to your library again. iskillo tells you if that happens.`,
    // A Codex pin made by an earlier iskillo, which didn't note whether the skill was on there (#82).
    earlierStateGuessed: (skill: string, tool: string, on: boolean) =>
      `${skill} was pinned by an earlier version of iskillo, which didn't note whether it was on in ${tool}. This change leaves it ${on ? "on" : "off"} in ${tool}, going by ${tool}'s settings for every skill named ${skill}.`,
    // A pin copies only plain files (#82); `links` and `folders` are paths inside the skill's folder.
    copyLeavesOut: (tool: string, links: string[], folders: string[]) =>
      `The copy for ${tool} has only the skill's plain files. It leaves out ${[
        links.length > 0 ? `${links.length === 1 ? "a link" : `${links.length} links`} (${links.join(", ")})` : "",
        folders.length > 0 ? `${folders.length === 1 ? "an empty folder" : `${folders.length} empty folders`} (${folders.join(", ")})` : "",
      ]
        .filter(Boolean)
        .join(" and ")}, so check the copy still works as you expect.`,
    appliesToRepository: (tool: string, repository: string) => `${tool} keeps one Just-me file for all of ${repository}, so this applies to all of ${repository}: its other folders and worktrees too.`,
  },

  // Asked before the first change saved in a project file the team shares through git.
  share: {
    title: "Change it for the whole team?",
    where: (tool: string) => `${tool} keeps this project setting in a file the project shares through git:`,
    teammates: "Teammates get this change too once the file is committed.",
    once: "iskillo won't ask again about this file while it's open.",
    confirm: "Change it for the team",
    cancel: "Don't change it",
  },

  // Check my setup: results on Home, and each finding in words.
  check: {
    list: (words: string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(words),
    heading: (n: number) => (n === 0 ? "Your setup check" : `${n} ${n === 1 ? "thing" : "things"} from your setup check`),
    nothing: "Nothing needs a look in what was checked.",
    // Exactly what was and wasn't checked, under the results and in the summary.
    counted: (whole: number, partly: number) => `${whole} skills, plugins, MCP servers, settings files and folders checked whole${partly > 0 ? `, ${partly} checked in part` : ""}.`,
    coverage: (checked: string, notChecked: string) => `Checked: ${checked}. Not checked: ${notChecked}.`,
    covered: {
      skillsEverywhere: "skills loaded everywhere",
      plugins: "every plugin, with its hooks, in Claude Code, Codex and OpenCode",
      mcpServers: "how each MCP server runs, with secret values hidden",
      projects: "projects' own skills, plugins and MCP servers",
      settingsHooks: "hooks in Claude Code's and Codex's settings, yours and each project's",
      commandsAndAgents: "commands and agents, yours and each project's",
      setup: "switches, links and leftovers",
    },
    notCovered: {
      mcpValues: "the values MCP servers are given (environment and headers)",
      openCodePackages: "OpenCode plugins installed as packages",
      accountConnectors: "claude.ai connectors",
      instructionFiles: "instruction files (CLAUDE.md, AGENTS.md)",
      commandsInSettings: "commands and agents written inside settings files, and managed settings",
      worktrees: "worktrees of a project",
    },
    running: "Checking your setup. Reading only.",
    // While a check runs (#98): how far it has got, and for how long.
    progress: {
      label: "Setup check",
      starting: "Reading what's installed",
      counted: (checked: number, total: number) => `Checked ${checked} of ${total}`,
      reading: "Reading",
      elapsed: (seconds: number) => (seconds < 60 ? `${seconds} s` : `${Math.floor(seconds / 60)} min ${seconds % 60} s`),
      again: "Checking again, because your setup changed while it was being checked.",
      againWithResult: "Checking again, because your setup changed while it was being checked. What's shown is from the check before.",
      background: "It keeps going while you look. What it finds shows here and on Home when it's done.",
    },
    failed: (reason: string) => `Couldn't check your setup: ${reason}`,
    again: "Check again",
    checkedAgain: "Checked again.",
    goThrough: "Go through them",
    someNames: (names: string[]) => (names.length <= 8 ? names.join(", ") : `${names.slice(0, 8).join(", ")} and ${names.length - 8} more`),
    ifFixed: "If you fix it:",
    whatYouCanDo: "What you can do:",
    fixedAlready: "You fixed this. You can undo it in Activity.",
    showSteps: "Show steps",
    backupStep: "Saves a backup first. You can undo this in Activity.",
    place: {
      library: "the skills library",
      harness: (tool: string) => `${tool}'s skills folder`,
    },
    mismatch: {
      title: (n: number, off: string, on: string) => `${n} ${n === 1 ? "skill is" : "skills are"} off in ${off} but still on in ${on}`,
      detail: (n: number, off: string, on: string, tools: number) =>
        `You turned ${n === 1 ? "this skill" : "these skills"} off in ${off}. ${on} ${tools === 1 ? "sees" : "see"} the same ${n === 1 ? "skill" : "skills"} and still ${tools === 1 ? "has" : "have"} ${n === 1 ? "it" : "them"} on.`,
      outcome: (off: string, on: string) => `${on} will load the same skills as ${off}. Nothing is deleted.`,
      step: (n: number, tool: string, file: string) => `Turns ${n} ${n === 1 ? "skill" : "skills"} off in ${tool} (${file})`,
      fix: (n: number, on: string) => `Turn ${n === 1 ? "it" : "them"} off in ${on} too`,
    },
    seenTwice: {
      title: (n: number, tool: string) => `${n} ${n === 1 ? "skill shows" : "skills show"} up more than once in ${tool}`,
      detail: (tool: string) => `${tool} reads more than one skills folder and finds these in more than one of them.`,
      openCodeDetail: "OpenCode reads its own skills folder, the skills library and Claude Code's skills folder, and finds these in more than one of them. Under the same folder name it loads only one copy, so nothing is broken.",
      todo: "Nothing is broken. iskillo can't fix this.",
      fix: "Fix duplicates",
      outcome: (extra: number, linked: number) =>
        [
          extra > 0 ? `${extra} ${extra === 1 ? "skill" : "skills"} will show up in one folder fewer in OpenCode.` : "",
          linked > 0 ? `${linked} ${linked === 1 ? "skill" : "skills"} OpenCode only finds in Claude Code's folder will stay in OpenCode when you stop it reading that folder.` : "",
          "Nothing gets turned off.",
        ]
          .filter(Boolean)
          .join(" "),
      // `folder` is OpenCode's own skills folder as the core shows it (~/.config/opencode/skills by default).
      unlinkStep: (folder: string, names: string) => `Removes the extra links in ${folder} to ${names}. The skills library has the same skills under the same names, so OpenCode loads the same copy.`,
      linkStep: (names: string, folder: string) => `Links ${names} into ${folder} under the same names, from Claude Code's skills folder.`,
      ownFolder: "OpenCode's own skills folder",
      undoStep: "You can undo this in Activity.",
      // The step only the user can take: iskillo never changes OpenCode's service settings.
      claudeFolderStep: "To have OpenCode find each skill once, stop it reading Claude Code's skills folder yourself: run opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1, then opencode service restart. This also hides every project's .claude/skills folder from OpenCode.",
      claudeFolderFirst: "Fix duplicates first, or skills OpenCode only finds in Claude Code's folder will disappear from OpenCode.",
      keptLinks: (n: number, names: string) =>
        `The extra ${n === 1 ? "link" : "links"} to ${names} in OpenCode's folder ${n === 1 ? "stays" : "stay"}: another skills folder links through ${n === 1 ? "it" : "them"}, and removing ${n === 1 ? "it" : "them"} would break that folder's skill.`,
      otherNames: (n: number, names: string) =>
        `${names} ${n === 1 ? "is" : "are"} linked into OpenCode's folder under another name too, so OpenCode lists ${n === 1 ? "it" : "them"} twice. iskillo leaves these links alone: removing one would change the name OpenCode knows the skill by, and the setting that turns it off. Remove the one you don't use yourself.`,
    },
    then: "Then:",
    leftover: {
      title: (place: string) => `A folder in ${place} isn't a skill`,
      detail: (tools: string, n: number) => `There's no skill in it, so ${tools} ${n === 1 ? "ignores" : "ignore"} it. It may be left over from an old install or a sync tool.`,
      todo: "Look inside, and delete it yourself if you don't need it. iskillo never deletes it for you.",
    },
    dangling: {
      title: (place: string) => `A link in ${place} points to a folder that's gone`,
      detail: (target: string) => `It points to ${target}, which isn't there any more. The skill was probably moved or uninstalled.`,
      todo: "Delete the link if you don't need the skill, or install the skill again.",
    },
    unreadable: {
      title: "A settings file can't be read",
      detail: "What it says may not be in effect, and iskillo won't change it until it can be read again.",
      todo: "Open the file and put it right, or restore it from a backup.",
    },
    notChecked: {
      title: (item: string) => `${item} couldn't be fully checked`,
      detail: "iskillo couldn't read some of its files, or not all of them, so it doesn't know what's in them.",
      todo: "Have a look at these files yourself before you trust it.",
      ordinaryTitle: (n: number) => `Git history, broken links and claude.ai connectors weren't read in ${n} ${n === 1 ? "item" : "items"}`,
      ordinaryDetail: "The check doesn't read a repository's own history (its .git folder), links to files and folders that are gone, or claude.ai connectors, which are defined in your account, not on this computer.",
      ordinaryTodo: "Nothing, unless you don't expect them there.",
      file: (file: string, why: string) => `${file}: ${why}`,
      more: (n: number) => `and ${n} more ${n === 1 ? "file" : "files"}`,
      skipped: {
        unreadable: "couldn't be read",
        linkLeavesItem: "a link to something outside the folder",
        notUnderstood: "sets up hooks or servers, but isn't valid JSON or TOML",
        special: "not a file",
        gitFolder: "git history",
        brokenLink: "a link to something that's gone",
        package: "a package OpenCode installs itself, which iskillo doesn't open",
        connector: "a claude.ai connector, defined in your account, not on this computer",
      },
    },
    // Why a fix isn't offered.
    blocked: {
      wouldAlsoTurnOff: (skills: string, tool: string) => `iskillo can't fix this in one go: it would also turn off ${skills} in ${tool}, which has the same switch. You can turn skills off one by one in My setup.`,
      nameIsAPattern: (skill: string, tool: string) => `iskillo can't fix this: ${tool} reads ${skill}'s folder name as a pattern for other skills too. Rename the folder first.`,
      settingsUnusable: (file: string) => `iskillo can't fix this: ${file} can't be read or edited.`,
      nothingToChange: (tool: string) => `iskillo can't fix this: the setting that decides it isn't one iskillo writes in ${tool}.`,
    },
    rule: {
      where: (item: string, place: string) => `${item} · ${place}`,
      alsoIn: (place: string) => `also ${place}`,
      todo: "Read the file, and turn the item off in My setup if you don't trust it.",
    },
  },

  // The first-launch walkthrough.
  firstLaunch: {
    readingTitle: "Looking at your AI tools",
    readingOnly: "Reading settings only. Nothing will change.",
    readNothingChanged: "iskillo only read files. Nothing changed.",
    lookingForTools: "Looking for AI tools",
    found: (tool: string, version: string | null) => (version ? `Found ${tool} ${version}` : `Found ${tool}`),
    noTools: "No supported AI tools found",
    readingSkills: "Reading skills and MCP servers",
    readSkills: (skills: number, servers: number) => `Read ${skills} ${skills === 1 ? "skill" : "skills"} and ${servers} MCP ${servers === 1 ? "server" : "servers"}`,
    checking: "Checking skills and their plugins for warning signs",
    checked: "Checked skills and their plugins for warning signs",
    goOnWhileChecking: "Go on while it checks",
    done: "done",
    inProgress: "in progress",
    summaryTitle: "Here's your setup",
    summaryLede: "What each AI tool loads everywhere, side by side.",
    findings: (n: number) => `${n} ${n === 1 ? "finding" : "findings"}`,
    bySeverity: (n: number, level: string) => `${n} ${level.toLowerCase()}`,
    fixable: (n: number) =>
      n === 0 ? "None of them can be fixed here, but each says what you can do." : `${n} can be fixed here, one at a time. Each fix shows what it changes, saves a backup, and can be undone in Activity.`,
    later: "Later",
    showMe: "Show me",
    progress: (at: number, of: number) => `${at} of ${of}`,
    back: "Back",
    skip: "Skip",
    next: "Next",
    doneTitle: "All set for now",
    doneText: (fixed: number, left: number) => `${fixed} fixed, ${left} left for later.`,
    doneNote: "Anything left stays on Home, and you can check again from there.",
    goHome: "Go to Home",
  },

  toast: {
    undo: "Undo",
    dismiss: "Dismiss",
  },

  activity: {
    listLabel: "Changes, newest first",
    loading: "Reading Activity…",
    outsideDesktopApp: "Activity shows when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read Activity: ${reason}`,
    empty: "Nothing changed yet. Turn something on or off in My setup and it shows up here.",
    showFiles: (n: number) => `Show files (${n})`,
    undo: "Undo",
    undoLabel: (what: string) => `Undo: ${what}`,
    undoneAt: (time: string) => `Undone at ${time}`,
    historyCleared: "Can't be undone: history cleared",
    time: (at: Date, now: Date) =>
      at.toDateString() === now.toDateString()
        ? at.toLocaleTimeString("en", { hour: "numeric", minute: "2-digit" })
        : at.toLocaleString("en", { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }),
  },

  pages: {
    home: {
      lede: "What each AI tool has turned on, and anything that needs a look.",
    },
    setup: {
      lede: "Turn skills, MCP servers and plugins on or off, everywhere or for one project.",
    },
    add: {
      lede: "One search across skills.sh, the MCP Registry and plugin marketplaces. Or paste a GitHub link.",
    },
    updates: {
      lede: "Newer versions of the things you've added. Review each one before you take it.",
    },
    activity: {
      lede: "Every change iskillo has made. Each file is backed up first, and each change can be undone on its own until you clear the history in Settings.",
    },
    settings: {
      lede: "How iskillo looks after your AI tools.",
    },
    placeholder: {
      title: "Nothing here yet",
      body: "This page is still being built.",
    },
  },

  settings: {
    aboutHeading: "About",
    aboutOpen: "About iskillo",
    loading: "Reading your settings…",
    outsideDesktopApp: "Your settings show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read your settings: ${reason}`,
    problem: "Your saved settings couldn't be read, so iskillo is using the defaults. Changing a setting saves them again.",
    saved: "Saved.",
    saveFailed: "Couldn't save your settings.",
    explainHeading: "Explain this",
    explainLede: "When you ask for a second opinion on a safety check, this AI tool reads the files and explains them in plain words. It uses your own plan.",
    explainLegend: "AI tool for Explain this",
    automatic: "Automatic",
    automaticDetail: "The first one on this computer: Claude Code, then Codex.",
    notOffered: "Can't run without tools, so Explain this doesn't use it.",
    updatesHeading: "Updates",
    checkForUpdates: "Check for updates when iskillo opens",
    checkForUpdatesDetail: "Asks GitHub for the newest version of iskillo and of the skills and plugins you added from GitHub. GitHub sees which ones are asked about. Nothing else about you or your setup is sent, and nothing is updated without you.",
    on: "On",
    off: "Off",
    historyHeading: "History",
    historyLede: "iskillo keeps a backup of every change it makes, so each one can be undone from Activity. It never deletes these backups on its own.",
    clearHistory: "Clear history…",
    historyCleared: (count: number, bytes: number) =>
      count === 0 ? `History cleared, freeing about ${formatBytes(bytes)}.` : `History cleared: ${changesWord(count)}, about ${formatBytes(bytes)} freed. They can no longer be undone.`,
    historyNotRemoved: (folders: string[]) =>
      `Couldn't delete ${folders.join(", ")} in iskillo's data folder. ${folders.length === 1 ? "It" : "They"} may be in use or not writable. Clear history again later to try again, or delete ${folders.length === 1 ? "it" : "them"} yourself.`,
    privacyHeading: "Privacy",
    privacy: "iskillo sends no usage data. It goes online only when you search, add or check something, and for the update checks above if they're on.",
  },

  clearHistory: {
    title: "Clear history?",
    loading: "Working out what to clear…",
    lede: (count: number, bytes: number) => `This removes the backups of ${changesWord(count)} in Activity, about ${formatBytes(bytes)}.`,
    noUndo: "Activity keeps listing them, but cleared changes can no longer be undone. Clearing history can't be undone either.",
    leftovers: (bytes: number) => `No change in Activity needs what's left in the backups folder. Clearing frees about ${formatBytes(bytes)}.`,
    nothing: "There's no history to clear.",
    kept: (count: number) =>
      `${count === 1 ? "One change" : `${count} changes`} iskillo didn't finish ${count === 1 ? "keeps its" : "keep their"} backups, so ${count === 1 ? "it" : "they"} can still be undone or finished.`,
    keep: "Keep history",
    confirm: "Clear history",
    changed: "Activity changed since this was worked out, so nothing was cleared. This is what would be cleared now.",
    failed: (reason: string) => `Couldn't clear history. Nothing was removed. ${reason}`,
    stopped: (folders: string[]) =>
      `Couldn't clear all of the history, and ${folders.join(", ")} in iskillo's data folder couldn't be moved back. The changes whose backups ${folders.length === 1 ? "it holds" : "they hold"} can no longer be undone. Clear history again to finish removing ${folders.length === 1 ? "it" : "them"}.`,
    desktopOnly: "History can be cleared when iskillo runs as the desktop app.",
  },

  itemUpdates: {
    marker: "Update available",
    loading: "Reading what the last check found…",
    outsideDesktopApp: "Updates show when iskillo runs as the desktop app.",
    checkNow: "Check now",
    checking: "Checking…",
    checkedAt: (when: string) => `Last checked ${when}.`,
    neverChecked: "Not checked yet. iskillo checks when it opens if update checks are on in Settings, or when you choose Check now.",
    checkFailed: (reason: string) => `Couldn't check: ${reason}`,
    availableHeading: "Update available",
    noneAvailable: "No updates found for the skills and plugins iskillo can check.",
    autoHeading: "Kept up to date by Claude Code",
    autoLede: "Claude Code updates these plugins by itself, so there's nothing to review here.",
    autoUpdates: "Auto-updates via Claude Code",
    unknown: (count: number) => `${count} ${count === 1 ? "item" : "items"} couldn't be checked (offline, or not from GitHub). They aren't marked as up to date.`,
    scope: "iskillo checks skills added with npx skills and Claude Code plugins. Items another installer manages, like Orchestra's, are updated there.",
    skill: "Skill",
    plugin: "Plugin",
    from: (repository: string) => `From ${repository}`,
    newVersion: (version: string) => `Version ${version}`,
    pinned: (tools: string) => `Pinned for ${tools}`,
    review: "Review update",
    reviewLabel: (name: string) => `Review update for ${name}`,
  },

  reviewUpdate: {
    title: (name: string) => `Update for ${name}`,
    comingNext: "Seeing what changed comes next",
    body: "A newer version is out. Soon iskillo will show what changed and check it for safety before you take it. Until then, you can look at it where it came from.",
    version: (version: string) => `The newer version is ${version}.`,
    source: "See it on GitHub",
    noSource: "iskillo doesn't know where to show it.",
    nothingChanges: "Nothing changes until you take the update.",
    close: "Done",
  },

  appUpdate: {
    available: (version: string) => `iskillo ${version} is available.`,
    getIt: "Get it from GitHub",
    upToDate: "You have the newest version.",
  },

  about: {
    title: "About iskillo",
    body: "iskillo shows what your AI tools load and lets you change it safely. It backs up every file before changing it, and every change can be undone.",
    version: (version: string) => `Version ${version}`,
    versionLoading: "Checking version…",
    versionUnavailable: "The version shows when iskillo runs as the desktop app.",
    done: "Done",
  },

  modal: {
    close: "Close",
  },

  searchAdd: {
    searchLabel: "Search or paste a GitHub link",
    searchPlaceholder: "Search, or paste a GitHub link",
    search: "Search",
    searchEmpty: "Type what you're looking for, or paste a GitHub link.",
    searching: "Searching skills.sh, the MCP Registry and plugin marketplaces…",
    found: (n: number, query: string) => `${n} ${n === 1 ? "result" : "results"} for “${query}”`,
    kindsLabel: "Type",
    kinds: { all: "All", skill: "Skills", mcpServer: "MCP servers", plugin: "Plugins" },
    kind: { skill: "Skill", mcpServer: "MCP server", plugin: "Plugin" },
    resultsHeading: "Results",
    compatLabel: "Works with",
    compat: { works: "works", unsupported: "doesn't work", notChecked: "not checked" },
    compatChip: (tool: string, level: string) => `${tool}: ${level}`,
    why: {
      cannotConnect: (tool: string) => `${tool} can't connect to it the ways it's offered.`,
      otherFormat: (tool: string, madeFor: string) => `It's a plugin for ${madeFor}; ${tool} can't use it.`,
      claudeCodePluginInCodex: "Codex reads some Claude Code plugins. iskillo doesn't check which yet.",
      claudeCodePluginInCodexMarketplace: "A Codex marketplace lists it in Claude Code's plugin format. iskillo doesn't check whether Claude Code can use it yet.",
      unknownTransport: "The registry doesn't say how to run it in a way iskillo knows.",
      sourceCodexSkips: "The marketplace gets it from a kind of source Codex skips.",
    },
    catalog: {
      skillsSh: "skills.sh",
      mcpRegistry: "MCP Registry",
      marketplace: (tool: string, name: string) => `${tool} marketplace ${name}`,
    },
    installs: (n: number) => `${n.toLocaleString("en-US")} ${n === 1 ? "install" : "installs"}`,
    checkAndInstall: "Check and install",
    checkAndInstallLabel: (name: string) => `Check and install ${name}`,
    notOnGitHub: "Not on GitHub, so it can't be checked yet",
    noResults: (query: string) => `No results for “${query}”.`,
    noneOfKind: (kind: string) => `No ${kind} found for this search.`,
    pasteHint: "If you know where it lives, paste its GitHub link in the search box. iskillo checks it the same way before anything is installed.",
    catalogsHeading: "Some catalogs weren't searched",
    failed: (catalog: string, reason: string) => `Couldn't search ${catalog}: ${reason}`,
    tooShort: (catalog: string, least: number) => `${catalog} needs at least ${least} letters, so it wasn't searched.`,
    note: "Every result goes through a safety check before anything is installed. Installing never runs code.",
    notCheckable: "That address can't be checked yet: paste a github.com/owner/repo link.",
    desktopOnly: "Search runs in the desktop app. You can still paste a GitHub link here to open its safety check.",
    failedToStart: (message: string) => `Search couldn't run: ${message}`,
  },

  // One severity scale everywhere; "Expected" is a separate, neutral label.
  severity: {
    "high-risk": "High risk",
    "check-this": "Check this",
    minor: "Minor",
    info: "Info",
    expected: "Expected",
  },

  safety: {
    pageTitle: "Safety check",
    crumb: "Safety check",
    crumbLabel: "Breadcrumb",
    /** "github.com/owner/repo" from a full link, for display. */
    displayLink: (link: string) => link.replace(/^https?:\/\/(www\.)?/, "").replace(/\/+$/, ""),
    kind: { plugin: "Plugin", skill: "Skill", skills: "Skills", mcp: "MCP server", repository: "Repository" },
    source: (kind: string, link: string) => `${kind} from ${link}, at commit `,
    exactVersion: "This exact version is what gets installed.",

    checking: (link: string) => `Checking ${link}…`,
    checkingBody: "Fetching that exact commit and reading every file. Nothing in it runs.",

    noLinkTitle: "Nothing to check yet",
    noLinkBody: "Paste a GitHub link and iskillo checks it before anything is installed.",
    noLinkAction: "Paste a link on Search and add",

    failure: {
      notGitHubTitle: "That isn't a GitHub link",
      notGitHubBody: "Paste a link to a GitHub repository, such as https://github.com/owner/repository.",
      repoNotFoundTitle: (repo: string) => `There's no public repository ${repo}`,
      repoNotFoundBody: "Check the spelling in the link. Private repositories can't be checked yet.",
      refNotFoundTitle: (repo: string, ref: string) => `${repo} has no branch, tag or commit “${ref}”`,
      refNotFoundBody: "Check the link, or check the repository's default branch instead.",
      folderNotFoundTitle: (folder: string) => `There's no folder ${folder} in that version`,
      folderNotFoundBody: "Check the link, or check the whole repository instead.",
      networkTitle: "Couldn't reach GitHub",
      networkBody: "Check your internet connection, then try again.",
      otherTitle: "The check couldn't finish",
      otherBody: "Try again. If it keeps happening, the details below may help.",
      desktopOnlyTitle: "Safety checks run in the desktop app",
      desktopOnlyBody: "Open iskillo on your computer to check this link.",
      tryAgain: "Try again",
      tryAnother: "Try another link",
      checkDefaultBranch: "Check the default branch",
      checkWholeRepo: "Check the whole repository",
    },

    checked: (things: string[]) => `Checked: ${things.join(", ")}.`,
    checkedPart: (read: number, all: number, things: string[]) => `Checked in ${read} of ${all} files: ${things.join(", ")}.`,
    /** Names the first few files; `count` can be more than are named. */
    notChecked: (files: string[], count: number) => {
      const named = files.slice(0, 3).join(", ");
      const more = count > 3 ? ` and ${count - 3} more` : "";
      return count === 1 ? `1 file wasn't checked: ${named}.` : `${count} files weren't checked: ${named}${more}.`;
    },
    leftOut: (files: string[]) => {
      const named = files.slice(0, 3).join(", ");
      const more = files.length > 3 ? ` and ${files.length - 3} more` : "";
      return files.length === 1 ? `1 file won't be installed: ${named}.` : `${files.length} files won't be installed: ${named}${more}.`;
    },
    searched: (n: number) =>
      n === 1 ? "1 image, font or media file was only searched for hidden commands." : `${n} images, fonts or media files were only searched for hidden commands.`,
    canDoHeading: "What it can do once it's on",
    findingsHeading: "Findings",
    findingsCount: (n: number) => `${n}`,
    seeIt: (file: string, line: number | null) => (line === null ? `See it in ${file}` : `See it in ${file}, line ${line}`),
    alsoIn: (file: string, line: number | null) => (line === null ? `Also in ${file}` : `Also in ${file}, line ${line}`),
    openInFiles: "Open in all files",
    insideHeading: "What's inside",
    insideColumns: { kind: "Kind", name: "Name", file: "File" },
    insideKind: { plugin: "plugin", skill: "skill", mcp: "MCP server", hook: "hook", script: "script", binary: "program" },
    hookName: (event: string, matcher: string | null) => (matcher ? `${event} (${matcher})` : event),
    hookDetail: (command: string) => `Runs ${command}`,
    binaryDetail: "Compiled program. Its code can't be read.",
    scriptDetail: "A script your AI tool can run",
    fileCount: (n: number) => (n === 1 ? "1 file in all." : `${n} files in all.`),
    viewAllFiles: "View all files",
    whoHeading: "Who made it",
    flagged: "worth a look",

    target: "Installs for every AI tool that can use it, everywhere.",
    change: "Change",
    changeLabel: "Change where it installs",
    decisionLabel: "Install decision",
    dontInstall: "Don't install",
    installOff: "Install, keep it off",
    installOn: "Install and turn on",
  },

  // The Install dialog (variant A): Where, which AI tools, turn on, what will happen.
  install: {
    title: (name: string) => `Install ${name}`,
    lede: (link: string) => `Skill from ${link}, exactly as checked, at commit `,
    ledeFor: {
      skill: (link: string) => `Skill from ${link}, exactly as checked, at commit `,
      plugin: (link: string) => `Plugin from ${link}, exactly as checked, at commit `,
      mcpServer: (link: string, version: string | null) =>
        `MCP server from ${link}${version ? `, version ${version} of its package` : ""}. The safety check read this repository at commit `,
    },
    // What the safety check didn't read, for an MCP server.
    mcpNotChecked: (isPackage: boolean) =>
      isPackage
        ? "Its AI tools download the package from its registry when they start it. That download and the packages it needs weren't checked, only this repository, whose own package file names the same version."
        : "It runs on someone else's server. Nothing on that server was checked, only this repository.",
    where: "Where",
    everywhere: "Everywhere",
    onlyInOneProject: "Only in one project",
    whichSkill: "Which skill",
    skillAt: (name: string, path: string) => `${name} (${path})`,
    whichTools: "Which AI tools get it",
    justMe: "Just me",
    sharedViaGit: "Shared via git",
    sharingLegend: (tool: string) => `Who gets this setting in ${tool}`,
    sharedWarn: "Teammates get this setting when they pull the project.",
    noteTurnedOffThere: (tool: string) => `${tool} reads your library, so iskillo turns it off there for you.`,
    noteEverywhereOnly: (project: string) =>
      `Codex has one setting for this skill, used everywhere, so it can't keep it to ${project}. Tick it to use it everywhere in Codex, or leave it unticked to keep Codex out.`,
    notePinnedThere: (tool: string) => `${tool} keeps its pinned copy of a skill of this name, so this one stays off there. To use this one there instead, Unpin it there after installing.`,
    noteNoJustMe:
      "OpenCode can't keep a project setting just for you: it only reads the project's own files, which your team gets through git. Ticked, this setting is shared via git.",
    noteCantLoad: (tool: string) => `${tool} can't load this.`,
    noteNoOffSwitch: (tool: string) => `${tool} can't keep an MCP server off everywhere, so it only gets it turned on.`,
    turnOn: "Turn on right after installing",
    turnOnHelp: "Turn this off to install it and try it later.",
    turnOnRisky: "It starts off because the safety check found high risks. You can turn it on later from My setup.",
    riskAck: (titles: string[]) => `I understand the risk and want to turn it on now. ${titles.join(". ")}.`,
    whatHappens: "What will happen",
    planning: "Working out what will happen…",
    showSteps: (n: number) => `Show steps and files (${n} ${n === 1 ? "file" : "files"}). Each one is backed up first, and you can undo.`,
    reviewCaption: "Planned changes per AI tool",
    columns: { tool: "AI tool", change: "What changes", file: "File", who: "Who gets it" },
    library: "Library",
    noFile: "No file changes",
    usesLibrary: "Uses it from your library",
    stepWords: {
      addToLibrary: (item: string, isFolder: boolean) => (isFolder ? `Add ${item} to your library` : "Record where it came from"),
      link: "Link it in from your library",
      turnOffEverywhere: (project: string | null) => (project ? `Turn it off everywhere except ${project}` : "Turn it off"),
      turnOn: (project: string | null) => (project ? `Turn it on for ${project}` : "Turn it on"),
      addItem: (item: string, isFolder: boolean) => (isFolder ? `Copy ${item} in, exactly as checked` : `Add ${item} to its settings`),
    },
    // An MCP server's secrets are never written: it reads them from the environment.
    needsSetup: (variables: string[], tools: string[]) =>
      `Needs setup: set ${listOf(variables)} in your environment, then restart ${listOf(tools)}. iskillo writes only ${variables.length === 1 ? "a reference to it" : "references to them"}, never the value.`,
    outcome: {
      getsIt: (project: string | null, tools: string[], all: boolean) => {
        const list = all ? "all 3 AI tools" : listOf(tools);
        return project ? `Only ${project} gets it, in ${list}.` : `Every project gets it, in ${list}.`;
      },
      everywhereIn: (tools: string[]) => `${listOf(tools)} gets it everywhere: it has one setting for this skill, used everywhere.`,
      startsOn: "It starts turned on.",
      keptOffForRisk: "It stays off because of its high-risk findings.",
      staysOff: "It stays off until you turn it on.",
      turnedOff: (tools: string[]) =>
        `${listOf(tools)} won't use it: iskillo turns it off there, because ${tools.length > 1 ? "they read" : "it reads"} your library.`,
      shared: (n: number) => (n === 1 ? "1 setting is shared with your team via git." : `${n} settings are shared with your team via git.`),
      nothingShared: "Nothing is shared with your team.",
    },
    cancel: "Cancel",
    installOn: "Install and turn on",
    installOff: "Install, keep it off",
    installing: "Installing…",
    justInstalled: "Just installed",
    target: (tools: string[], project: string | null) =>
      tools.length === 0 ? "Installs for no AI tool yet." : `Installs for ${listOf(tools)}, ${project ? `only in ${project}` : "everywhere"}.`,
    failure: {
      unknownCheck: "This check has expired, so iskillo can't install from it. Check the link again.",
      checkAgain: "Check again",
      changedOutside: (what: string) => `${what} changed outside iskillo, so nothing was installed. Here's the plan as it is now; try again if it still looks right.`,
      changedSinceShown: "This plan is out of date, so nothing was installed. Here's the plan as it is now; try again if it still looks right.",
      alreadyInstalled: (name: string, folder: string) => `${name} is already in your library (${folder}). Replacing it comes in a later version.`,
      alreadyInHarness: (name: string, tool: string, at: string) => `${tool} already has something called ${name} (${at}), so nothing was installed.`,
      pluginAlreadyInstalled: (name: string, at: string) => `${name} is already installed (${at}). Replacing it comes in a later version.`,
      choosePlugin: (plugins: string[]) => `What was checked has several plugins (${plugins.join(", ")}). Installing one of several comes in a later version.`,
      mcpNotPinned: (server: string, version: string | null) =>
        `${server} doesn't name one exact version of its package${version ? ` (it says ${version})` : ""}, so iskillo can't install exactly what was checked.`,
      mcpNotSupported: (server: string, reason: string) => `iskillo can't install ${server} yet: ${reason}.`,
      mcpUnsupported: {
        noWayToRun: "it has no package iskillo can run and no remote address",
        registry: (registry: string) => `its package comes from ${registry}, and iskillo installs only npm and PyPI packages so far`,
        arguments: "its package needs command-line arguments, which iskillo doesn't write yet",
        template: "a value in it is filled in from parts iskillo doesn't fill in yet",
        unsafeName: "a name in it isn't one iskillo can write safely",
        notHttps: "its remote address isn't an https:// address",
        notTheCheckedPackage: "the package its server.json names isn't the one in this repository (its own package.json or pyproject.toml names another package or version)",
      },
      noOffSwitch: (tool: string) => `${tool} can't keep an MCP server off everywhere. Turn it on, or leave ${tool} out.`,
      cantLoad: (tool: string) => `${tool} can't load this. Leave ${tool} out.`,
      noSkill: "There's nothing iskillo can install in what was checked yet: no skill, plugin or MCP server it can install exactly.",
      chooseSkill: "Pick which skill to install.",
      nestedSkills: (skill: string, nested: string[]) =>
        `${skill}'s folder also holds other skills (${nested.join(", ")}). Codex would load those even while ${skill} is off, so iskillo can't install it yet.`,
      copyChanged: "The files changed since they were checked, so iskillo can't install them. Check the link again.",
      sameFileEverywhere: (tool: string, file: string) =>
        `This project's settings file is also the one used everywhere (${file}), so ${tool} can't keep the skill to this project that way.`,
      nothingPicked: "Pick at least one AI tool.",
      sharingNotPossible: (tool: string) => `${tool} can't save a project setting that way.`,
      sharedThroughGit: "This project's settings.local.json is shared through git, so it can't hold a Just-me setting. Nothing was installed.",
      shareInstead: "Share the setting via git instead",
      alsoTurns: (on: boolean, skills: string[], tool: string, project: string | null) => `turn ${on ? "on" : "off"} ${listOf(skills)} in ${tool}${project ? ` in ${project}` : ""}`,
      wouldChangeOthers: (skill: string, changes: string[], tools: number, canLeaveOut: boolean) =>
        `Installing ${skill} would also ${listOf(changes)}, which ${tools === 1 ? "knows" : "know"} them by the same name. Nothing was installed. ${
          canLeaveOut ? `Untick ${tools === 1 ? "that AI tool" : "those AI tools"}` : "Choose differently"
        }, or rename one of the skills first.`,
      // Claude Code's own "name only" / "only when you ask" under the new folder's name, which iskillo never overwrites.
      claudeCodeListsTheName: (name: string, listing: string, file: string) =>
        `Claude Code's settings already list a skill called ${name} as “${listing}” (${file}), a setting iskillo leaves as it is. Nothing was installed. Remove that entry with /skills in Claude Code, or untick Claude Code.`,
      other: (message: string) => `Couldn't install it. ${message}`,
      desktopOnly: "Installing works in the iskillo desktop app.",
    },
  },

  files: {
    title: (name: string) => `All files in ${name}`,
    intro: (link: string) => `${link}, at commit `,
    readOnly: "Read only: nothing here runs.",
    back: "Back to the report",
    treeLabel: "Files",
    wholeRepo: "About the whole repository",
    findingsInFile: (n: number) => (n === 0 ? "No findings in this file" : n === 1 ? "1 finding in this file" : `${n} findings in this file`),
    findingsCount: (n: number) => (n === 1 ? "1 finding" : `${n} findings`),
    contents: (path: string) => `Contents of ${path}`,
    findingsHeading: "Findings",
    noFindings: "No warning signs in any file.",
    opening: "Opening…",
    binary: (bytes: number) => `This is a compiled program or other non-text file (${formatBytes(bytes)}). Its code can't be read here.`,
    tooLarge: (bytes: number) => `This file is too big to show here (${formatBytes(bytes)}).`,
    couldNotOpen: "This file couldn't be opened.",
  },

  // Explain this: a second opinion from the user's own AI tool. It can add
  // concerns but never removes a finding, so the copy never calls it a verdict.
  explain: {
    heading: "Second opinion",
    intro: (tool: string) => `Ask ${tool} on this computer to read the files and explain, in everyday words, what it's for, what it could do and any concerns, with its advice at the end. It can't run or change anything.`,
    introLooking: "Looking for an AI tool on this computer to ask…",
    notice: (tool: string) => `Uses your ${tool} plan. Takes up to a minute.`,
    run: "Explain this",
    running: (tool: string) => `${tool} is reading the files. It can't run or change anything.`,
    cancel: "Cancel",
    cancelled: "Cancelled. Its answer won't be shown.",
    resultHeading: (tool: string) => `What ${tool} says`,
    resultNote: (tool: string) => `Written by ${tool} on this computer. It can add concerns, but it can't remove the findings.`,
    again: "Ask again",
    tryAgain: "Try again",
    lookAgain: "Look again",
    checkAgain: "Check again",
    noHarnessTitle: "No AI tool here can explain this",
    noHarnessBody: "Explain this asks Claude Code or Codex, and neither is on this computer. OpenCode isn't asked: it can't run without tools.",
    unavailableTitle: (tool: string) => `${tool} isn't on this computer`,
    unavailableBody: "Install it, or look again for another AI tool to ask.",
    unavailableChosenBody: "Install it, or choose another AI tool in Settings.",
    openSettings: "Settings",
    notOfferedTitle: (tool: string) => `${tool} can't explain this`,
    notOfferedBody: "It can't run without tools, so Explain this doesn't ask it.",
    timedOutTitle: (tool: string) => `${tool} took too long`,
    timedOutBody: "It was stopped after 90 seconds. Try again, maybe later.",
    failedTitle: (tool: string) => `${tool} couldn't explain it`,
    failedBody: "Try again. If it keeps happening, the details below may help.",
    unknownCheckTitle: "This check has expired",
    unknownCheckBody: "iskillo keeps only the most recent checks. Check it again, then ask for a second opinion.",
    otherTitle: "Explain this couldn't run",
    desktopOnlyTitle: "Explain this works in the desktop app",
    desktopOnlyBody: "Open iskillo on your computer to ask for a second opinion.",
  },

  harness: {
    claude: "Claude Code",
    codex: "Codex",
    opencode: "OpenCode",
  },

  // An item's page (Item detail A): the AI tool × place grid of switches.
  uninstall: {
    title: (item: string) => `Uninstall ${item} from everywhere?`,
    lede: "This removes it from your library and from every AI tool and project that uses it.",
    loading: "Working out what changes…",
    listLabel: (n: number) => `What changes (${n})`,
    library: "Library",
    aProject: "a project",
    removeFolder: (item: string) => `Remove ${item} from your library`,
    removeRecord: "Remove its record from your library's list",
    removeLibraryLink: "Remove this other name for it in your library, a link that would lead nowhere",
    stopsSeeing: (tool: string) => `${tool} stops seeing it, because it's gone from your library`,
    removeLink: (tool: string) => `Remove the link in ${tool}`,
    clearSetting: (tool: string) => `Clear its on/off setting in ${tool}`,
    clearSettingIn: (tool: string, project: string) => `Clear its on/off setting for ${project} in ${tool} (just me)`,
    otherChange: (tool: string) => `Change its setting in ${tool}`,
    brokenLink: (project: string) => `Stops working in ${project}: the project reaches it through this link, which will lead nowhere. iskillo leaves a project's own files alone.`,
    keptShared: (tool: string, project: string) => `Stays: its setting for ${project} in ${tool}, which your team shares via git and may still use.`,
    keptOthers: (tool: string, skills: string) => `Stays: its setting in ${tool}, which is also about ${skills}.`,
    keptOutside: (tool: string, project: string) => `Stays: its setting for ${project} in ${tool}, whose file leads outside the project.`,
    keptPinnedSwitch: (tool: string) => `Stays: its setting in ${tool} that keeps the library's copy off while the pinned copy is on.`,
    keptPinned: (tool: string) => `Stays: the copy pinned for ${tool}. It keeps working at the version you pinned.`,
    backup: "Every file is backed up first, and the skill's folder is kept, so you can undo this in Activity.",
    keep: "Keep it",
    confirm: "Uninstall from everywhere",
    notFound: "This skill isn't installed any more.",
    installedBy: (item: string) => `Orchestra installed ${item}, so uninstall it with Orchestra.`,
    comesWithPlugin: (item: string, plugin: string) => `${item} comes with the ${plugin} plugin. Uninstall the plugin instead.`,
    notInLibrary: (item: string) => `${item} isn't in your library, so iskillo doesn't uninstall it. To stop using it, turn it off.`,
    notAFolder: (item: string) => `${item}'s place in your library is a link to a folder elsewhere, so iskillo doesn't uninstall it. To stop using it, turn it off.`,
    nestedSkills: (item: string, nested: string) => `${item}'s folder also holds ${nested}, which uninstalling it would remove too, so iskillo doesn't uninstall it.`,
    changedOutside: (file: string) => `${file} changed after this was shown, so nothing was uninstalled. Here's what would change now.`,
    changedSinceShown: "This preview is out of date, so nothing was uninstalled. Here's what would change now.",
    desktopOnly: "Uninstall works when iskillo runs as the desktop app.",
    failed: (reason: string) => `Nothing was uninstalled: ${reason}`,
  },
  // Why Pin a copy or Unpin isn't possible (src/pins.ts words the core's reasons).
  pin: {
    notFound: "This skill isn't there any more.",
    notSeen: (tool: string) => `${tool} doesn't load this skill.`,
    installedBy: "Orchestra installed it and keeps it updated.",
    comesWithPlugin: (plugin: string) => `It comes with the ${plugin} plugin, which keeps it updated.`,
    notInLibrary: "It isn't in your library: it's already a plain folder that library updates don't reach.",
    alreadyPinned: (tool: string) => `It's already pinned for ${tool}.`,
    notPinned: (tool: string) => `It isn't pinned for ${tool}.`,
    notLinked: (tool: string) => `${tool} doesn't reach it through a link in its own skills folder, so there's no link to replace with a copy.`,
    notNative: (tool: string) => `${tool} doesn't read it straight from your library, so there's nothing to turn off there for a copy.`,
    reachedTwice: (tool: string, n: number) => `${tool} finds it in ${n} places, so a copy in one of them would still leave the library's copy loaded.`,
    openCodeKeysByName: "OpenCode turns skills on and off by name and keeps one skill per name, so it can't keep the library's copy off while a pinned copy is on.",
    openCodeReadsClaudeFolder:
      "OpenCode also reads Claude Code's skills folder, so a pinned copy there would be a second skill of the same name for OpenCode. To pin it, first stop OpenCode reading that folder: run `opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1`, then `opencode service restart`.",
    sharedFolder: (tool: string, folder: string) => `${tool}'s own skills folder (${folder}) is the same folder as your library or another AI tool's, so a copy there would reach them too.`,
    inTheWay: (place: string) => `Something is already at ${place}, where the copy would go.`,
    nestedSkills: (nested: string) => `Its folder also holds ${nested}, which a copy would load too.`,
    libraryGone: (folder: string) => `It's gone from your library (${folder}), so there's nothing to go back to. The pinned copy stays.`,
    unreadable: (file: string) => `iskillo couldn't read ${file}.`,
    notReplaced: (tool: string) => `The copy pinned for ${tool} is still there. Unpin it instead.`,
    libraryThere: (tool: string) => `It's still in your library, so unpin it for ${tool} instead.`,
    // Unpin and Remove the copy move the copy into iskillo's data folder whole, which can't cross drives (#82).
    dataFolderOnAnotherDrive: (folder: string) => `iskillo keeps the copy in its data folder (${folder}) so you can undo this, and that folder is on another drive, where the copy can't be moved whole.`,
    changedOutside: (file: string) => `${file} changed outside iskillo, so nothing was written. Here's the current state.`,
    // The library's copy changed between iskillo looking at it and copying it (npx skills update ran, say), #82.
    libraryChanged: (folder: string) => `Your library's copy of this skill (${folder}) changed while iskillo was pinning it, so nothing was pinned. Look at it again, then pin it if you still want to.`,
    desktopOnly: "Pin a copy works when iskillo runs as the desktop app.",
  },
  detail: {
    crumbLabel: "Breadcrumb",
    pageTitle: "Item",
    kind: { skill: "Skill" },
    loading: "Reading this skill…",
    outsideDesktopApp: "An item's details show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read this item: ${reason}`,
    goneTitle: "This item isn't installed any more",
    goneBody: "It was uninstalled, or its folder was removed. Changes iskillo made are listed in Activity, with Undo.",
    openActivity: "Open Activity",
    backToSetup: "Back to My setup",
    from: (source: string) => `From ${source}`,
    version: (version: string) => `version ${version}`,
    commit: (commit: string) => `commit ${commit.slice(0, 7)}`,
    updated: (date: string) => `updated ${date}`,
    date: (at: string) => new Date(at).toLocaleDateString("en", { day: "numeric", month: "short", year: "numeric" }),
    reviewUpdate: "Review update",
    autoUpdates: "Auto-updates via Claude Code. Its plugin's marketplace keeps it up to date, so there's nothing to review here.",
    updateHint: (version: string | null) => `${version ? `Version ${version} is available` : "An update is available"}. Nothing changes until you review it.`,
    managedTitle: "Managed elsewhere.",
    managed: {
      orchestra: "Orchestra installed this skill. Update or uninstall it with Orchestra. You can still turn it on or off here.",
      plugin: (plugin: string) => `This skill comes with the ${plugin} plugin, which turns it on and off. Turn the plugin on or off instead.`,
    },
    legend: "An outlined switch follows your Everywhere setting. Only a project's own settings are labelled, and they win over Everywhere.",
    gridCaption: (item: string) => `Where ${item} is on, by AI tool and place. Use the arrow keys to move between cells.`,
    where: "Where",
    everywhereSub: "Every folder, unless a project says otherwise",
    worktreeSub: (project: string) => `Worktree, follows ${project}`,
    everywhereWhere: "everywhere",
    cellLabel: (tool: string, where: string) => `${tool}, ${where}`,
    cellInherited: (tool: string, where: string) => `${tool}, ${where}, follows Everywhere`,
    cellUnseen: (tool: string, where: string, why: string) => `${tool}, ${where}: can't use it. ${why}`,
    cellFollows: (tool: string, where: string, on: boolean, project: string) => `${tool}, ${where}: ${on ? "on" : "off"}, follows ${project}`,
    cellManaged: (tool: string, where: string) => `${tool}, ${where}, managed elsewhere`,
    compat: { works: "Works", partial: "Partly works", unsupported: "Doesn't work" },
    partial: {
      allowedToolsIgnored: "It asks for a limited set of tools (allowed-tools). OpenCode ignores that, so there it can use any tool.",
    },
    unsupported: {
      orchestraFolder: (tool: string) => `${tool} doesn't read Orchestra's folder, and Orchestra didn't link it in.`,
      plugin: (tool: string, owner: string) => `It comes with a ${owner} plugin, and ${tool} can't load ${owner} plugins.`,
      onlyIn: (tool: string, folder: string) => `It's only in ${folder}, which ${tool} doesn't read.`,
      pinned: (tool: string, copy: string) => `${tool} uses a pinned copy instead, at ${copy}.`,
    },
    notesLabel: "How it gets to each AI tool",
    reach: {
      native: (tool: string, folder: string) => `${tool} reads it straight from ${folder}.`,
      linked: (tool: string, folder: string, target: string) => `${tool} sees it through a link in ${folder}, which points to ${target}.`,
      ownFolder: (tool: string, folder: string) => `It's a plain folder in ${folder}, which ${tool} reads.`,
      pinned: (tool: string, folder: string) => `It's a frozen copy in ${folder}, which ${tool} reads.`,
      plugin: (plugin: string) => `It comes with the ${plugin} plugin, which turns it on and off.`,
      seenTwice: (tool: string, n: number) => `${tool} finds it ${n} times, in more than one folder.`,
      orchestraLinked: "Orchestra linked it there and keeps it updated.",
    },
    // ADR 0008: Codex reads skill switches only from the user's own config.
    codexEverywhereOnly: "Codex only has one setting for this skill, used everywhere, so its project cells follow Everywhere.",
    saveAs: "Save project changes as",
    saveAsHint: "For AI tools that can keep a project setting just for you. OpenCode always saves in the project's files.",
    advanced: "Advanced",
    advancedLabel: (tool: string) => `Advanced, ${tool}`,
    pinBody: (tool: string) => `Pin a frozen copy for ${tool}, so it keeps this version when your library's copy changes.`,
    // What a pin holds against, per AI tool (verified in pins.rs).
    pinHolds: {
      claude: "Careful: npx skills update and npx skills remove replace a copy pinned for Claude Code with its link to your library again. iskillo tells you if that happens.",
      codex: "Library updates, npx skills update included, leave a copy pinned for Codex as it is.",
      opencode: "",
    },
    pinReplaced: (tool: string, copy: string) => `npx skills replaced the copy pinned for ${tool} (${copy}) with its link to your library again, so ${tool} uses your library's copy now.`,
    pinGone: (tool: string, copy: string) => `The copy pinned for ${tool} (${copy}) is gone.`,
    pinReplacedSince: (date: string) => `It was pinned on ${date}. Pin again to freeze the version your library has now, or forget the pin.`,
    pinAgain: "Pin again",
    pinAgainLabel: (item: string, tool: string) => `Pin again, ${item} for ${tool}`,
    forgetPin: "Forget this pin",
    forgetPinLabel: (item: string, tool: string) => `Forget this pin, ${item} for ${tool}`,
    pin: "Pin a copy",
    pinLabel: (item: string, tool: string) => `Pin a copy of ${item} for ${tool}`,
    pinnedSince: (date: string, copy: string) => `Pinned: frozen copy since ${date}, at ${copy}.`,
    unpin: "Unpin",
    unpinLabel: (item: string, tool: string) => `Unpin ${item} for ${tool}`,
    unpinBody: (tool: string) => `Unpin to follow your library again in ${tool}. The copy is kept in iskillo's data folder, so you can undo this in Activity.`,
    pinUnavailable: (reason: string) => `Pin isn't available here. ${reason}`,
    unpinUnavailable: (reason: string) => `Unpin isn't available. ${reason}`,
    // A pinned copy whose library skill was uninstalled (#82).
    pinLibraryGone: (tool: string, date: string, copy: string, folder: string) =>
      `Pinned on ${date}, and it's gone from your library (${folder}) since, so there's nothing to unpin to. ${tool} keeps using the copy at ${copy}.`,
    removeCopyBody: (tool: string) => `Remove the copy so ${tool} stops using it. iskillo keeps it in its data folder, so you can undo this in Activity.`,
    removeCopy: "Remove the copy",
    removeCopyLabel: (item: string, tool: string) => `Remove the copy of ${item} pinned for ${tool}`,
    removeCopyUnavailable: (reason: string) => `Removing the copy isn't available. ${reason}`,
    // A pinned copy's own page foot: it isn't uninstalled, it's unpinned or removed under Advanced.
    uninstallPinnedCopy: "This is a pinned copy, so it isn't uninstalled. Unpin it, or remove it, under Advanced above.",
    removeHeading: "Remove from everywhere",
    removeHint: "To stop using it in one place, turn it off there instead. Uninstall removes it from your library and every AI tool.",
    uninstall: "Uninstall…",
    uninstallNotInLibrary: "This skill isn't in your library: it's a folder in an AI tool's own skills folder, so iskillo doesn't uninstall it. To stop using it, turn it off.",
    uninstallProjectsOwn: "This skill is in the project's own files, so it comes and goes with the project. To stop using it, turn it off.",
    uninstallWithOrchestra: "Uninstall it with Orchestra",
    uninstallWithOrchestraHint: "Orchestra installed this skill, so uninstall it with Orchestra.",
    uninstallWithPlugin: (plugin: string) => `Uninstall the ${plugin} plugin instead`,
    uninstallWithPluginHint: (plugin: string) => `This skill comes with the ${plugin} plugin, so it goes when the plugin is uninstalled.`,
    openItem: (item: string) => `Open ${item}`,
  },
  // Make available in Codex (#37): link a skill Orchestra keeps where Codex doesn't look into Codex's own skills folder.
  makeAvailable: {
    action: "Make available in Codex",
    // On a skill's page, the button in Codex's Everywhere cell.
    cellLabel: (skill: string) => `Make available in Codex: ${skill}`,
    // On a group row in My setup.
    groupLabel: (group: string, n: number) => `Make available in Codex: ${n === 1 ? "the skill" : `all ${n} skills`} in ${group}`,
    hint: "Links it from Orchestra's folder into Codex's skills folder, turned off. Orchestra still owns and updates it. Undo in Activity.",
    // Why Codex doesn't see it, then the hint, for a screen reader.
    whyAndHint: (why: string, hint: string) => `${why}. ${hint}`,
    made: (what: string) => `Made ${what} available in Codex, turned off there. Orchestra still owns and updates it.`,
    madeMany: (n: number) => `Made ${n} skills available in Codex, turned off there. Orchestra still owns and updates them.`,
    // A group change that left some skills alone: each with why.
    leftAlone: (n: number, which: string[]) => `${n} ${n === 1 ? "skill was" : "skills were"} left alone: ${which.join("; ")}.`,
    leftAloneBecause: (skill: string, why: string) => `${skill}, because ${why}`,
    why: {
      notFound: "iskillo can't find it",
      alreadyInCodex: "Codex already sees it",
      notAnotherInstallers: "it isn't a skill another installer keeps where Codex doesn't look",
      inTheWay: (at: string) => `something is already at ${at}`,
      sameFolderName: (other: string) => `it has the same folder name as ${other}`,
    },
    undone: (what: string) => `Undone: Codex doesn't see ${what} any more.`,
    undoneMany: (n: number) => `Undone: Codex doesn't see those ${n} skills any more.`,
    // The fix for a link iskillo made whose skill its owner uninstalled.
    linkRemoved: (skill: string) => `Removed the link to ${skill} from Codex's skills folder.`,
    linkRemovedUndone: (skill: string) => `Undone: the link to ${skill} is back in Codex's skills folder.`,
    danglingDetail: (skill: string, target: string) => `iskillo linked ${skill} into Codex's skills folder. Its owner uninstalled it, so the link points to ${target}, which isn't there any more, and Codex warns about it.`,
    danglingFix: "Remove the link",
    danglingOutcome: (skill: string) => `The link iskillo made for ${skill} goes, with Codex's setting for it.`,
    danglingStep: (link: string) => `Remove the link ${link}`,
  },
};

export type Copy = typeof en;

/** "1 change" or "3 changes". */
function changesWord(count: number): string {
  return count === 1 ? "1 change" : `${count} changes`;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} bytes`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
