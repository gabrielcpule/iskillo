// ESLint keeps two UI rules from AGENTS.md, and nothing else:
// - Tauri is reached only through src/bridge/ (src/bridge/core.ts);
// - every UI string lives in src/copy/ (src/copy/en.ts).
// It's not a style guide: add a rule here only to keep a rule AGENTS.md states.
//
// The parser is typescript-eslint's, which needs TypeScript 6's API: 7.0 has
// none. So package.json follows TypeScript 7.0's announcement for running both:
// `typescript` is `@typescript/typescript6` (what the parser loads; it reads
// syntax only, no types) and `@typescript/native` is TypeScript 7, whose `tsc`
// `pnpm typecheck` runs.
//
// `pnpm install` warns about two peers, on purpose:
// - the parser's optional `@typescript/native` (a TypeScript 7.1 build) is for
//   its opt-in tsgo backend, which this config doesn't use;
// - eslint-plugin-react 7.37.5 names ESLint 9 at most, but npm marks ESLint 9
//   "no longer supported", so this uses ESLint 10, on which the one rule used
//   here, jsx-no-literals, runs as written (it reads only `context.options`
//   and the source code).
import tsParser from "@typescript-eslint/parser";
import react from "eslint-plugin-react";

// Text in JSX may be only these: punctuation and symbols, never words.
const SYMBOLS = ["–", "—", "×", "/", "·", "…", "•", ":", ",", ".", "(", ")", "|", "+", "-", "%", "→", "←", "▸", "✓"];

// Attributes whose string values aren't text a person reads: classes, ids, form
// values, HTML and ARIA tokens, links and SVG geometry. Every other attribute's
// string, such as `aria-label`, `title`, `placeholder`, `alt` or a component's
// `label`, is UI text and belongs in src/copy/en.ts.
const NOT_TEXT = [
  "className", "id", "key", "type", "role", "scope", "htmlFor", "name", "value",
  "href", "target", "rel", "src", "lang", "dir", "autoComplete", "inputMode",
  "spellCheck", "tabIndex", "data-[a-z-]+",
  "aria-(hidden|live|atomic|relevant|busy|haspopup|expanded|pressed|checked|selected|current|disabled|modal|invalid|required|readonly|orientation|sort|autocomplete|multiline|multiselectable|controls|owns|labelledby|describedby|details|errormessage|activedescendant|flowto|level|posinset|setsize|colcount|colindex|colspan|rowcount|rowindex|rowspan|valuemin|valuemax|valuenow)",
  "xmlns", "viewBox", "focusable", "preserveAspectRatio", "d", "points", "transform",
  "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "width", "height",
  "fill", "stroke", "strokeWidth", "strokeLinecap", "strokeLinejoin", "opacity",
];
// Our components' own token props (Modal's `size`, ToolsTable's `labelledBy`,
// SettingsPage's Choice `harness`, Severity's `level`): only token-shaped
// values such as "wide" or "check-this" may be written there.
// A new prop that takes a token through a ternary, such as
// `variant={on ? "primary" : "ghost"}`, is refused until it's added here. That's
// intended: each token prop is named here on purpose.
const TOKEN_PROPS = ["size", "labelledBy", "harness", "level"];
const TOKEN = "/^[a-z][a-zA-Z0-9-]*$/";

const WORD = "/\\p{L}/u";
const names = (list) => `/^(${list.join("|")})$/`;
const TEXT_ATTRIBUTE = `JSXAttribute:not([name.name=${names([...NOT_TEXT, ...TOKEN_PROPS])}])`;
const TOKEN_PROP = `JSXAttribute[name.name=${names(TOKEN_PROPS)}]`;
const INPUT_BUTTON_VALUE =
  'JSXOpeningElement[name.name="input"]:has(JSXAttribute[name.name="type"][value.value=/^(submit|button|reset)$/]) > JSXAttribute[name.name="value"]';
// A branch of `a ? "x" : "y"`, `a && "x"` or `a ?? "x"`, one level deep.
const BRANCH = ":matches(ConditionalExpression, LogicalExpression)";
// Where a string sits as an attribute's value: plain, in braces, or as a
// branch in braces.
const VALUE_PATHS = ["", "JSXExpressionContainer > ", `JSXExpressionContainer > ${BRANCH} > `];

const ATTRIBUTE_MESSAGE =
  "UI text goes in src/copy/en.ts (AGENTS.md): use a copy string for this attribute.";
const CHILD_MESSAGE = "UI text goes in src/copy/en.ts (AGENTS.md): use a copy string here.";
const TAURI_MESSAGE =
  "Call Tauri only through src/bridge/core.ts (AGENTS.md): add a function to the bridge and import that.";

// The copy rule's no-restricted-syntax half. jsx-no-literals' own
// `noAttributeStrings` refuses every attribute string, className included, and
// can spare only exact values, so attributes are checked here instead; and it
// doesn't look into a branch, so `{on ? "On" : "Off"}` between tags is here too.
// Not covered: nested ternaries, and strings held in variables or returned by
// functions; review still catches those.
const COPY_SELECTORS = [
  ...VALUE_PATHS.flatMap((path) => [
    { selector: `${TEXT_ATTRIBUTE} > ${path}Literal[value=${WORD}]`, message: ATTRIBUTE_MESSAGE },
    { selector: `${TEXT_ATTRIBUTE} > ${path}TemplateLiteral > TemplateElement[value.raw=${WORD}]`, message: ATTRIBUTE_MESSAGE },
    { selector: `${TOKEN_PROP} > ${path}Literal[value=${WORD}]:not([value=${TOKEN}])`, message: ATTRIBUTE_MESSAGE },
  ]),
  // A button's text: `<input type="submit" value="Save">`, plain, in braces
  // or as a branch.
  ...VALUE_PATHS.flatMap((path) => [
    { selector: `${INPUT_BUTTON_VALUE} > ${path}Literal[value=${WORD}]`, message: ATTRIBUTE_MESSAGE },
    { selector: `${INPUT_BUTTON_VALUE} > ${path}TemplateLiteral > TemplateElement[value.raw=${WORD}]`, message: ATTRIBUTE_MESSAGE },
  ]),
  { selector: `:matches(JSXElement, JSXFragment) > JSXExpressionContainer > ${BRANCH} > Literal[value=${WORD}]`, message: CHILD_MESSAGE },
  { selector: `:matches(JSXElement, JSXFragment) > JSXExpressionContainer > ${BRANCH} > TemplateLiteral > TemplateElement[value.raw=${WORD}]`, message: CHILD_MESSAGE },
];
// The bridge rule's half: no-restricted-imports doesn't see `import("…")`.
const DYNAMIC_TAURI = { selector: "ImportExpression[source.value=/^@tauri-apps\\x2F/]", message: TAURI_MESSAGE };

export default [
  { ignores: ["dist/", "playwright-report/", "test-results/"] },

  {
    files: ["**/*.{ts,tsx}"],
    languageOptions: {
      parser: tsParser,
      parserOptions: { ecmaFeatures: { jsx: true } },
    },
    linterOptions: { reportUnusedDisableDirectives: "error" },
  },

  // Tauri only through the bridge.
  {
    files: ["**/*.{ts,tsx}"],
    ignores: ["src/bridge/**"],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              regex: "^@tauri-apps/",
              message: TAURI_MESSAGE,
            },
          ],
        },
      ],
      // Flat config replaces no-restricted-syntax per block, so the last block
      // repeats this.
      "no-restricted-syntax": ["error", DYNAMIC_TAURI],
    },
  },

  // UI strings only in src/copy/. Tests keep their literal expectations.
  {
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/copy/**"],
    plugins: { react },
    rules: {
      // Text between tags, and a string or template literal in braces there
      // (`{"Save"}`, `{`${n} skills`}`). Branches and attributes are
      // COPY_SELECTORS, in the block below.
      "react/jsx-no-literals": [
        "error",
        { noStrings: true, ignoreProps: true, allowedStrings: SYMBOLS },
      ],
    },
  },
  {
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/copy/**", "src/bridge/**"],
    rules: {
      "no-restricted-syntax": ["error", ...COPY_SELECTORS, DYNAMIC_TAURI],
    },
  },
  // The bridge holds no UI, but keeps the copy rule's attribute and branch
  // checks; it may import Tauri, dynamically too.
  {
    files: ["src/bridge/**/*.{ts,tsx}"],
    rules: {
      "no-restricted-syntax": ["error", ...COPY_SELECTORS],
    },
  },
];
