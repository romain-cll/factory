import { useEffect, useRef, type ReactNode } from 'react'
import { ChatMessage, type ChatMessageData } from './chat-message'

type Props = {
  items: ChatMessageData[]
  header?: ReactNode
  empty: ReactNode
  composer: ReactNode
  resolveMention: (id: string) => string | null
  onOpenThread?: (id: string) => void
}

export function ChatView({ items, header, empty, composer, resolveMention, onOpenThread }: Props) {
  const scroller = useRef<HTMLDivElement | null>(null)
  const weight = items.reduce((total, item) => total + item.body.length, 0)

  useEffect(() => {
    const element = scroller.current
    if (element) element.scrollTop = element.scrollHeight
  }, [items.length, weight])

  return (
    <div className="relative flex min-h-0 flex-1 flex-col gap-2">
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
        {items.length === 0 ? (
          <div className="flex h-full flex-col">
            <div className="mx-auto w-full max-w-3xl pt-(--inset-lg) pb-(--inset-md)">{header}</div>
            <div className="flex flex-1 flex-col items-center justify-center gap-1 text-center">{empty}</div>
          </div>
        ) : (
          <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 pt-(--inset-lg) pb-(--inset-md)">
            {header}
            {items.map((item) => (
              <ChatMessage key={item.id} {...item} resolveMention={resolveMention} onOpenThread={onOpenThread} />
            ))}
          </div>
        )}
      </div>
      {composer}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-0 top-0 h-5 bg-gradient-to-b from-background to-transparent"
      />
    </div>
  )
}
