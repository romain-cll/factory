import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { useTranslation } from 'react-i18next'
import { SettingsDialog } from '@/components/settings-dialog'
import { Avatar, AvatarFallback } from '@/components/ui/avatar'
import { Icon } from '@/components/ui/icon'
import { ChevronDownIcon, LogoutIcon, SettingsIcon } from '@/components/ui/icons'
import { Popover, PopoverClose, PopoverContent, PopoverTitle, PopoverTrigger } from '@/components/ui/popover'
import { api } from '@/lib/api'
import { useSession } from '@/lib/session'

export function UserMenu() {
  const { t } = useTranslation()
  const authenticated = useSession((s) => s.authenticated)
  const logout = useSession((s) => s.logout)
  const [open, setOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const { data: account } = useQuery({
    queryKey: ['me'],
    queryFn: () => api.me(),
    enabled: authenticated,
    gcTime: 0,
  })

  if (!account) return <div className="h-10 rounded-full bg-(--ui-muted)" />

  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger>
          <Avatar>
            <AvatarFallback>{account.unique_username.trim().charAt(0)}</AvatarFallback>
          </Avatar>
          <span className="min-w-0 flex-1 truncate font-medium">@{account.unique_username}</span>
          <Icon icon={ChevronDownIcon} />
        </PopoverTrigger>
        <PopoverContent
          className="bg-(--ui-sidebar-background)"
          side="top"
          align="start"
          alignOffset={0}
          sideOffset={6}
        >
          <PopoverTitle className="sr-only">{t('app.account')}</PopoverTitle>
          <PopoverClose onClick={() => setSettingsOpen(true)}>
            <Icon icon={SettingsIcon} />
            {t('app.settings')}
          </PopoverClose>
          <PopoverClose onClick={logout}>
            <Icon icon={LogoutIcon} />
            {t('app.logout')}
          </PopoverClose>
        </PopoverContent>
      </Popover>
      <SettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} account={account} />
    </>
  )
}
