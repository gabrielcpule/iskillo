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
import tsParser from "@typescript-eslint/parser";
import react from "eslint-plugin-react";

// Text in JSX may be only these: punctuation and symbols, never words.
const SYMBOLS = ["–", "—", "×", "/", "·", "…", "•", ":", ",", ".", "(", ")", "|", "+", "-", "%", "→", "←", "▸", "✓"];

// Attributes whose string values aren't text a person reads: classes, ids, form
// values, HTML and ARIA tokens, links, SVG geometry, and our components' own token
// props (Modal's `size`, ToolsTable's `labelledBy`, SettingsPage's `harness`,
// SeverityIcon's `level`). Every other attribute's string, such as
// `aria-label`, `title`, `placeholder`, `alt` or a component's `label`, is UI
// text and belongs in src/copy/en.ts.
const NOT_TEXT = [
  "className", "id", "key", "type", "role", "scope", "htmlFor", "name", "value",
  "href", "target", "rel", "src", "lang", "dir", "autoComplete", "inputMode",
  "spellCheck", "tabIndex", "data-[a-z-]+",
  "aria-(hidden|live|atomic|relevant|busy|haspopup|expanded|pressed|checked|selected|current|disabled|modal|invalid|required|readonly|orientation|sort|autocomplete|multiline|multiselectable|controls|owns|labelledby|describedby|details|errormessage|activedescendant|flowto|level|posinset|setsize|colcount|colindex|colspan|rowcount|rowindex|rowspan|valuemin|valuemax|valuenow)",
  "xmlns", "viewBox", "focusable", "preserveAspectRatio", "d", "points", "transform",
  "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "width", "height",
  "fill", "stroke", "strokeWidth", "strokeLinecap", "strokeLinejoin", "opacity",
  "size", "labelledBy", "harness", "level",
].join("|");
const TEXT_ATTRIBUTE = `JSXAttribute:not([name.name=/^(${NOT_TEXT})$/])`;
const WORD = "/\\p{L}/u";
const ATTRIBUTE_MESSAGE =
  "UI text goes in src/copy/en.ts (AGENTS.md): use a copy string for this attribute.";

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
              message: "Call Tauri only through src/bridge/core.ts (AGENTS.md): add a function to the bridge and import that.",
            },
          ],
        },
      ],
    },
  },

  // UI strings only in src/copy/. Tests keep their literal expectations.
  {
    files: ["src/**/*.{ts,tsx}"],
    ignores: ["src/copy/**"],
    plugins: { react },
    rules: {
      // Text between tags, and a string or template literal in braces there
      // (`{"Save"}`, `{`${n} skills`}`). Attributes are the rule below.
      "react/jsx-no-literals": [
        "error",
        { noStrings: true, ignoreProps: true, allowedStrings: SYMBOLS },
      ],
      // A string with a letter in it, as an attribute's value or in braces
      // there, on any attribute that isn't one of NOT_TEXT. jsx-no-literals'
      // own `noAttributeStrings` refuses every attribute string, className
      // included, and can spare only exact values, so it can't do this.
      "no-restricted-syntax": [
        "error",
        { selector: `${TEXT_ATTRIBUTE} > Literal[value=${WORD}]`, message: ATTRIBUTE_MESSAGE },
        { selector: `${TEXT_ATTRIBUTE} > JSXExpressionContainer > Literal[value=${WORD}]`, message: ATTRIBUTE_MESSAGE },
        { selector: `${TEXT_ATTRIBUTE} > JSXExpressionContainer > TemplateLiteral > TemplateElement[value.raw=${WORD}]`, message: ATTRIBUTE_MESSAGE },
      ],
    },
  },
];
