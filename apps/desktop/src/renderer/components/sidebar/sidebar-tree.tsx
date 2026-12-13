import { type ReactNode } from 'react'
import { Link } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { TreeGroup, TreeItem, TreeItemIndicator, TreeItemLabel } from '@/components/ui/tree'

export function SidebarCategory({
  value,
  label,
  onAddChannel,
  children,
}: {
  value: string
  label: string
  onAddChannel: () => void
  children?: ReactNode
}) {
  const { t } = useTranslation()
  return (
    <TreeItem value={value}>
      <TreeItemLabel variant="section" data-channel-id={value} data-channel-kind="category">
        <span className="truncate">{label}</span>
        <TreeItemIndicator>
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.5"
            aria-hidden="true"
            className="size-3"
          >
            <path d="m9 18 6-6-6-6" />
          </svg>
        </TreeItemIndicator>
        <Button
          variant="ghost"
          size="sm"
          aria-label={t('channels.add', { category: label })}
          className="ml-auto opacity-0 group-hover/section:opacity-100 group-focus-within/section:opacity-100 focus-visible:opacity-100"
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.preventDefault()
            event.stopPropagation()
            onAddChannel()
          }}
        >
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.5"
            aria-hidden="true"
            className="size-3"
          >
            <path d="M12 5v14" />
            <path d="M5 12h14" />
          </svg>
        </Button>
      </TreeItemLabel>
      <TreeGroup variant="flat">{children}</TreeGroup>
    </TreeItem>
  )
}

export function SidebarChannel({ value, label }: { value: string; label: string }) {
  return (
    <TreeItem value={value}>
      <TreeItemLabel
        data-channel-id={value}
        data-channel-kind="channel"
        render={<Link to="/channels/$channelId" params={{ channelId: value }} />}
      >
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          aria-hidden="true"
          className="size-3 shrink-0 text-foreground"
        >
          <path d="M4 9h16" />
          <path d="M4 15h16" />
          <path d="M10 3 8 21" />
          <path d="M16 3l-2 18" />
        </svg>
        <span className="truncate">{label}</span>
      </TreeItemLabel>
    </TreeItem>
  )
}
