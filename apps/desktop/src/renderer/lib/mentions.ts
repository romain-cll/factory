const MENTION_TOKEN = /<@([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})>/gi

export type MentionChunk = {
  key: string
  text: string
  mention: boolean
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
