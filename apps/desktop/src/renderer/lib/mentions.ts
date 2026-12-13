const MENTION_TOKEN = /<@([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})>/gi

export type MentionChunk = {
  key: string
  text: string
  mention: boolean
}

export type MentionName = {
  id: string
  name: string
}

export function splitMentions(
  body: string,
  resolve: (id: string) => string | null,
  fallback: string,
): MentionChunk[] {
  const chunks: MentionChunk[] = []
  let index = 0
  for (const match of body.matchAll(MENTION_TOKEN)) {
    const start = match.index ?? 0
    if (start > index) {
      chunks.push({ key: `text-${index}`, text: body.slice(index, start), mention: false })
    }
    const id = match[1]
    chunks.push({
      key: `mention-${id}-${start}`,
      text: `@${resolve(id) ?? fallback}`,
      mention: true,
    })
    index = start + match[0].length
  }
  if (index < body.length) {
    chunks.push({ key: `text-${index}`, text: body.slice(index), mention: false })
  }
  return chunks
}

export function encodeMentions(body: string, names: MentionName[]): string {
  const longestFirst = [...names].filter((entry) => entry.name !== '').sort((a, b) => b.name.length - a.name.length)
  return longestFirst.reduce(
    (text, entry) => text.split(`@${entry.name}`).join(`<@${entry.id}>`),
    body,
  )
}

export function splitDraftMentions(draft: string, names: MentionName[]): MentionChunk[] {
  const handles = [...names]
    .filter((entry) => entry.name !== '')
    .sort((a, b) => b.name.length - a.name.length)
    .map((entry) => `@${entry.name}`)
  const chunks: MentionChunk[] = []
  let index = 0
  while (index < draft.length) {
    const handle = handles.find((candidate) => draft.startsWith(candidate, index))
    if (handle) {
      chunks.push({ key: `mention-${index}`, text: handle, mention: true })
      index += handle.length
      continue
    }
    let next = draft.length
    for (const candidate of handles) {
      const found = draft.indexOf(candidate, index + 1)
      if (found !== -1 && found < next) next = found
    }
    chunks.push({ key: `text-${index}`, text: draft.slice(index, next), mention: false })
    index = next
  }
  return chunks
}
