import { type ReactNode } from 'react'
import { Link } from '@tanstack/react-router'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import { Icon } from '@/components/ui/icon'
import { AddIcon, ChevronRightIcon, HashIcon } from '@/components/ui/icons'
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
          <Icon icon={ChevronRightIcon} size="xs" />
        </TreeItemIndicator>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t('channels.add', { category: label })}
          className="ml-auto opacity-0 group-hover/section:opacity-100 group-focus-within/section:opacity-100 focus-visible:opacity-100"
          onPointerDown={(event) => event.stopPropagation()}
          onClick={(event) => {
            event.preventDefault()
            event.stopPropagation()
            onAddChannel()
          }}
        >
          <Icon icon={AddIcon} size="xs" />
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
        <Icon icon={HashIcon} size="xs" className="text-foreground" />
        <span className="truncate">{label}</span>
      </TreeItemLabel>
    </TreeItem>
  )
}
