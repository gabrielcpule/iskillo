// Every word the UI shows, in English. Components never hold their own text:
// they read it from `copy` (see ./index.ts). A translation is another object
// of type `Copy`. Text that needs values is a function, so each language can
// order the words its own way.
//
// Voice: plain and lower-case for common nouns ("skills", "AI tools"); the
// glossary's capitalised terms stay in code and docs. "Harness" is shown as
// "AI tool". Paths, when shown, are secondary text.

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
    readOnly: "You can see what's on here. Turning things on and off from this page comes next.",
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
    },
    groupCount: (on: number, of: number) => `${on} of ${of} on`,
    groupItems: (n: number) => `${n} ${n === 1 ? "skill" : "skills"}`,
    showGroup: (group: string) => `Show the skills in ${group}`,
    managedElsewhere: "Managed elsewhere",
    on: "On",
    off: "Off",
    switchLabel: (item: string, tool: string) => `${item} in ${tool}`,
    comesWithPlugin: (plugin: string) => `Comes with the ${plugin} plugin`,
    notSeen: (tool: string) => `${tool} doesn't load this`,
    empty: "No skills found. Skills you add with npx skills, Orchestra or a plugin show up here.",
    loading: "Reading your skills…",
    outsideDesktopApp: "Your skills show when iskillo runs as the desktop app.",
    failed: (reason: string) => `Couldn't read your skills: ${reason}`,
    problemsHeading: "Couldn't read everything",
    danglingLink: (link: string) => `${link} points to a folder that's gone.`,
    unreadableFile: (file: string) => `${file} couldn't be read.`,
  },

  pages: {
    home: {
      lede: "What each AI tool has turned on, and anything that needs a look.",
    },
    setup: {
      lede: "Turn skills, MCP servers and plugins on or off, everywhere or for one project.",
    },
    add: {
      lede: "Find skills, MCP servers and plugins, check what they do, then add them.",
    },
    updates: {
      lede: "Newer versions of the things you've added. Review each one before you take it.",
    },
    activity: {
      lede: "Every change iskillo makes, with a way to undo it.",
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

  harness: {
    claude: "Claude Code",
    codex: "Codex",
    opencode: "OpenCode",
  },
};

export type Copy = typeof en;
