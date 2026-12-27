import { defineConfig } from 'eslint/config'
import tseslint from 'typescript-eslint'

const local = {
  name: 'local',
  rules: {
    'no-comments': {
      create(context) {
        return {
          Program() {
            for (const c of context.sourceCode.getAllComments()) {
              context.report({ loc: c.loc, message: 'comments are forbidden in this repo' })
            }
          },
        }
      },
    },
    'english-only': {
      create(context) {
        const FRENCH = /[àâäçéèêëîïôöùûüÀÂÄÇÉÈÊËÎÏÔÖÙÛÜ«»’œæ]/
        const check = (value, node) => {
          if (typeof value === 'string' && FRENCH.test(value)) {
            context.report({ node, message: 'French characters in source: the codebase is English-only (translations live in src/renderer/text/<locale>/)' })
          }
        }
        return {
          Literal(node) {
            if (typeof node.value === 'string') check(node.value, node)
          },
          TemplateElement(node) {
            check(node.value.cooked, node)
          },
        }
      },
    },
    'design-tokens': {
      meta: {
        schema: [
          {
            type: 'object',
            properties: { author: { type: 'boolean' } },
            additionalProperties: false,
          },
        ],
      },
      create(context) {
        const { author = false } = context.options[0] ?? {}
        const RADIUS = new Set(['xs', 'sm', 'md', 'lg', 'xl', 'full', 'none'])
        const FLUID = new Set(['full', 'auto', 'screen', 'min', 'max', 'fit', 'dvh', 'svh', 'lvh'])
        const allowed = (value) => value === '0' || value.startsWith('(') || value.startsWith('[')
        const check = (node, raw) => {
          for (const chunk of raw.split(/\s+/)) {
            const utility = chunk.split(':').pop() ?? ''
            if (author) {
              const height = /^(?:min-h|h)-(.+)$/.exec(utility)
              if (height && !FLUID.has(height[1]) && height[1] !== 'px' && !allowed(height[1])) {
                context.report({
                  node,
                  message: `numeric height "${utility}": use h-(--control-h-xs|sm|md|xl)`,
                })
                continue
              }
            } else {
              const padding = /^(?:p|px|py|pt|pb|pl|pr|ps|pe)-(.+)$/.exec(utility)
              if (padding && !allowed(padding[1])) {
                context.report({
                  node,
                  message: `numeric padding "${utility}": compose a component from src/renderer/components/ui instead`,
                })
                continue
              }
            }
            const radius = /^rounded(?:-(.+))?$/.exec(utility)
            if (radius && !RADIUS.has(radius[1]) && !(radius[1] && allowed(radius[1]))) {
              context.report({
                node,
                message: `"${utility}": follow the control size scale, rounded-xs to rounded-xl`,
              })
            }
          }
        }
        return {
          Literal(node) {
            if (typeof node.value === 'string') check(node, node.value)
          },
          TemplateElement(node) {
            check(node, node.value.cooked ?? '')
          },
        }
      },
    },
    'color-tokens': {
      create(context) {
        const FAMILIES =
          'slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|black|white'
        const PREFIXES =
          '(?:bg|text|border|ring|ring-offset|divide|outline|fill|stroke|shadow|from|via|to|decoration|placeholder|caret)'
        const PALETTE = new RegExp(`^${PREFIXES}(?:-[a-z]{1,2})?-(?:${FAMILIES})(?:-\\d{2,3})?$`)
        const LITERAL = /#[0-9a-fA-F]{3,8}\b|\b(?:rgb|hsl|oklch|lab|lch)\(/
        const RETIRED = new RegExp(
          `^${PREFIXES}-(?:background|foreground|popover(?:-foreground)?|muted(?:-foreground)?|faint-foreground|border|input|ring|scrim|primary(?:-foreground|-text|-tint)?|on-primary|secondary(?:-foreground)?|accent(?:-foreground)?|destructive(?:-foreground)?|success(?:-foreground)?|danger|on-danger|text(?:-secondary|-tertiary)?|surface(?:-sidebar|-raised|-sunken)?|line(?:-strong)?|focus|sidebar(?:-[\\w-]+)?|button-primary(?:-hover)?)$`,
        )
        const FOCUS = /^(?:ring|outline)-/
        const SHADOW = /^shadow-(?!\(--ui-shadow\))/
        const check = (node, raw) => {
          for (const chunk of raw.split(/\s+/)) {
            const utility = (chunk.split(':').pop() ?? '').replace(/\/[^/]*$/, '')
            if (!utility) continue
            if (PALETTE.test(utility)) {
              context.report({
                node,
                message: `palette color "${chunk}": use ui-sdk --ui-* tokens or the web.css default styles`,
              })
              continue
            }
            if (utility.includes('[') && LITERAL.test(utility)) {
              context.report({ node, message: `hardcoded color in "${chunk}": use ui-sdk --ui-* tokens` })
              continue
            }
            if (RETIRED.test(utility) || FOCUS.test(utility) || SHADOW.test(utility)) {
              context.report({
                node,
                message: `retired color utility "${chunk}": use ui-sdk --ui-* tokens or the web.css default styles`,
              })
            }
          }
        }
        return {
          Literal(node) {
            if (typeof node.value === 'string') check(node, node.value)
          },
          TemplateElement(node) {
            check(node, node.value.cooked ?? '')
          },
        }
      },
    },
    'ui-strings': {
      create(context) {
        const isClassAttr = (node) =>
          node.parent?.type === 'JSXAttribute' &&
          (node.parent.name?.name === 'className' || node.parent.name?.name === 'class')
        const UTILITY = /^[a-z0-9:\[\]().,/%#_-]+$/
        const isClassList = (value) =>
          /[0-9:[]/.test(value) && value.split(/\s+/).every((chunk) => UTILITY.test(chunk))
        return {
          Literal(node) {
            if (
              typeof node.value === 'string' &&
              /[A-Za-z] [A-Za-z]/.test(node.value) &&
              !isClassAttr(node) &&
              !isClassList(node.value)
            ) {
              context.report({ node, message: 'user-facing string literal in a screen: use t() from i18n' })
            }
          },
          TemplateLiteral(node) {
            for (const expr of node.expressions) {
              if (/\b(e|err|error)\b/.test(context.sourceCode.getText(expr))) {
                context.report({ node: expr, message: 'raw error interpolation in a screen: use translateError(code)' })
              }
            }
          },
        }
      },
    },
  },
}

export default defineConfig([
  {
    ignores: ['out/**', 'dist/**', 'node_modules/**', 'src/renderer/api/**'],
  },
  {
    files: ['**/*.{ts,tsx,js}'],
    extends: [tseslint.configs.recommended],
    plugins: { local },
    rules: {
      'local/no-comments': 'error',
      'local/english-only': 'error',
    },
  },
  {
    files: ['src/renderer/text/**/*.ts'],
    rules: { 'local/english-only': 'off' },
  },
  {
    files: ['src/renderer/text/en.ts'],
    rules: { 'local/english-only': 'error' },
  },
  {
    files: ['src/renderer/**/*.{ts,tsx}'],
    rules: { 'local/color-tokens': 'error' },
  },
  {
    files: ['src/renderer/**/*.tsx'],
    rules: { 'local/design-tokens': 'error' },
  },
  {
    files: ['src/renderer/components/ui/**/*.tsx'],
    rules: { 'local/design-tokens': ['error', { author: true }] },
  },
  {
    files: ['src/renderer/screens/**/*.{ts,tsx}'],
    rules: { 'local/ui-strings': 'error' },
  },
])
