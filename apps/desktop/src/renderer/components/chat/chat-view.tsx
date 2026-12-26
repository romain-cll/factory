import { useEffect, useRef, type ReactNode } from 'react'
import { ChatMessage, type ChatMessageData } from './chat-message'

type Props = {
  items: ChatMessageData[]
  header?: ReactNode
  empty: ReactNode
  notice?: ReactNode
  composer: ReactNode
  resolveMention: (id: string) => string | null
  onOpenThread?: (id: string) => void
  activeThreadId?: string | null
}

export function ChatView({
  items,
  header,
  empty,
  notice,
  composer,
  resolveMention,
  onOpenThread,
  activeThreadId,
}: Props) {
  const scroller = useRef<HTMLDivElement | null>(null)
  const weight = items.reduce((total, item) => total + item.body.length, 0)

  useEffect(() => {
    const element = scroller.current
    if (element) element.scrollTop = element.scrollHeight
  }, [items.length, weight])

  return (
    <div className="relative flex min-h-0 w-full flex-1 flex-col">
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
        {items.length === 0 ? (
          <div className="flex h-full flex-col">
            <div className="w-full pt-(--inset-lg) pb-(--inset-md)">{header}</div>
            <div className="flex flex-1 flex-col items-center justify-center gap-1 text-center">{empty}</div>
          </div>
        ) : (
          <div className="flex w-full flex-col gap-(--inset-md)">
            {header}
            {items.map((item) => (
              <ChatMessage
                key={item.id}
                {...item}
                active={item.id === activeThreadId}
                resolveMention={resolveMention}
                onOpenThread={onOpenThread}
              />
            ))}
          </div>
        )}
      </div>
      {notice}
      <div className="relative flex shrink-0 flex-col">
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-x-0 bottom-full z-10 h-5 bg-gradient-to-t from-(--ui-background) to-transparent"
        />
        {composer}
      </div>
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-x-0 top-0 h-5 bg-gradient-to-b from-(--ui-background) to-transparent"
      />
    </div>
  )
}
