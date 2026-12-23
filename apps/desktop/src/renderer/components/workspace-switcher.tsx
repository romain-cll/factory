import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { Icon } from '@/components/ui/icon'
import { CheckIcon, UnfoldIcon } from '@/components/ui/icons'
import { Listbox, ListboxItem, ListboxItemIndicator } from '@/components/ui/listbox'
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from '@/components/ui/popover'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

const initial = (name: string) => name.trim().charAt(0)

export function WorkspaceSwitcher() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const [open, setOpen] = useState(false)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const { data: workspaces } = useQuery({
    queryKey: ['workspaces'],
    queryFn: () => api.listWorkspaces(),
    enabled: authenticated,
    gcTime: 0,
  })
  const current = workspaces?.find((workspace) => workspace.id === selectedId) ?? workspaces?.[0]

  if (!current) return <div className="h-10 rounded-full bg-(--ui-muted)" />

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger>
        <Avatar>
          <AvatarFallback>{initial(current.name)}</AvatarFallback>
        </Avatar>
        <span className="min-w-0 flex-1 truncate font-medium">{current.name}</span>
        <Icon icon={UnfoldIcon} />
      </PopoverTrigger>
      <PopoverContent
        className="bg-(--ui-sidebar-background)"
        side="bottom"
        align="start"
        alignOffset={0}
        sideOffset={6}
      >
        <PopoverTitle className="sr-only">{t('app.workspaces')}</PopoverTitle>
        <Listbox
          variant="bare"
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
                <Icon icon={CheckIcon} />
              </ListboxItemIndicator>
            </ListboxItem>
          ))}
        </Listbox>
      </PopoverContent>
    </Popover>
  )
}
