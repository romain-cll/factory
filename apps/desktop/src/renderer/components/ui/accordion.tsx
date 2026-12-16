import { type ComponentProps, type ReactNode } from 'react'
import {
  Accordion as UiAccordion,
  AccordionHeader as UiAccordionHeader,
  AccordionItem as UiAccordionItem,
  AccordionPanel as UiAccordionPanel,
  AccordionTrigger as UiAccordionTrigger,
} from '@ui-sdk/react/accordion'
import { Icon } from '@/components/ui/icon'
import { ChevronDownIcon } from '@/components/ui/icons'
import { cn } from '@/lib/utils'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function Accordion({ className, ...props }: ClassNameProp<ComponentProps<typeof UiAccordion>>) {
  return <UiAccordion className={cn(`min-w-0`, className)} {...props} />
}

export function AccordionItem({ className, ...props }: ClassNameProp<ComponentProps<typeof UiAccordionItem>>) {
  return <UiAccordionItem className={cn(`min-w-0`, className)} {...props} />
}

export function AccordionHeader({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAccordionHeader>>) {
  return <UiAccordionHeader className={cn(`m-0`, className)} {...props} />
}

type TriggerProps = ClassNameProp<ComponentProps<typeof UiAccordionTrigger>> & { children?: ReactNode }

export function AccordionTrigger({ className, children, ...props }: TriggerProps) {
  return (
    <UiAccordionTrigger
      className={cn(
        `group flex w-full cursor-pointer items-center gap-2 text-left text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/40 data-disabled:cursor-default`,
        className,
      )}
      {...props}
    >
      {children}
      <Icon
        icon={ChevronDownIcon}
        size="xs"
        className="ml-auto shrink-0 transition-transform group-data-open:rotate-180"
      />
    </UiAccordionTrigger>
  )
}

export function AccordionPanel({
  className,
  ...props
}: ClassNameProp<ComponentProps<typeof UiAccordionPanel>>) {
  return <UiAccordionPanel className={cn(`min-w-0 overflow-hidden`, className)} {...props} />
}
