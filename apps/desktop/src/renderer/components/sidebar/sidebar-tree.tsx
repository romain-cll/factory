import { type ReactNode } from 'react'
import { Link } from '@tanstack/react-router'
import { TreeGroup, TreeItem, TreeItemIndicator, TreeItemLabel } from '@/components/ui/tree'

export function SidebarCategory({
  value,
  label,
  children,
}: {
  value: string
  label: string
  children?: ReactNode
}) {
  return (
    <TreeItem value={value}>
      <TreeItemLabel variant="section">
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
        <span className="truncate">{label}</span>
      </TreeItemLabel>
      <TreeGroup>{children}</TreeGroup>
    </TreeItem>
  )
}

export function SidebarChannel({ value, label }: { value: string; label: string }) {
  return (
    <TreeItem value={value}>
      <TreeItemLabel render={<Link to="/channels/$channelId" params={{ channelId: value }} />}>
        <span className="truncate">{label}</span>
      </TreeItemLabel>
    </TreeItem>
  )
}
