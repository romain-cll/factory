import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { Listbox, ListboxItem, ListboxItemIndicator } from '@/components/ui/listbox'
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from '@/components/ui/popover'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

const initial = (name: string) => name.trim().charAt(0)

export function SidebarHeader() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const [open, setOpen] = useState(false)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const { data: workspaces } = useQuery({
    queryKey: ['workspaces'],
    queryFn: () => api.listWorkspaces(),
    enabled: authenticated,
  })
  const current = workspaces?.find((workspace) => workspace.id === selectedId) ?? workspaces?.[0]

  if (!current) return <div className="h-12" />

  return (
    <div className="p-2">
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger>
          <Avatar>
            <AvatarFallback>{initial(current.name)}</AvatarFallback>
          </Avatar>
          <span className="min-w-0 flex-1 truncate font-medium">{current.name}</span>
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            aria-hidden="true"
            className="size-4 shrink-0 text-neutral-400"
          >
            <path d="m7 15 5 5 5-5" />
            <path d="m7 9 5-5 5 5" />
          </svg>
        </PopoverTrigger>
        <PopoverContent side="bottom" align="start" alignOffset={0} sideOffset={6}>
          <PopoverTitle className="sr-only">{t('app.workspaces')}</PopoverTitle>
          <Listbox
            label={t('app.workspaces')}
            value={current.id}
            onValueChange={(value) => {
              if (value === null) return
              setSelectedId(value)
              setOpen(false)
            }}
          >
            {(workspaces ?? []).map((workspace) => (
              <ListboxItem key={workspace.id} value={workspace.id}>
                <Avatar>
                  <AvatarFallback>{initial(workspace.name)}</AvatarFallback>
                </Avatar>
                <span className="truncate">{workspace.name}</span>
                <ListboxItemIndicator>
                  <svg
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    strokeWidth="2"
                    aria-hidden="true"
                    className="size-4"
                  >
                    <path d="M20 6 9 17l-5-5" />
                  </svg>
                </ListboxItemIndicator>
              </ListboxItem>
            ))}
          </Listbox>
        </PopoverContent>
      </Popover>
    </div>
  )
}
