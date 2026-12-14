import { type ComponentProps } from 'react'
import {
  TokenInput as UiTokenInput,
  TokenInputEditor as UiTokenInputEditor,
  TokenInputToken as UiTokenInputToken,
  type TokenInputProps,
} from '@ui-sdk/react/token-input'
import { cn } from '@/lib/utils'

export { createTokenInputController } from '@ui-sdk/react/token-input'

export type {
  Token,
  TokenCodec,
  TokenInputController,
  TokenInputSubmitDetails,
  TokenInputValue,
  TokenInputValueChangeDetails,
} from '@ui-sdk/react/token-input'

type ClassNameProp<T> = Omit<T, 'className'> & { className?: string }

export function TokenInput({ renderToken, ...props }: TokenInputProps) {
  return (
    <UiTokenInput
      renderToken={renderToken ?? ((token) => <TokenInputToken>{token.label}</TokenInputToken>)}
      {...props}
    />
  )
}

export function TokenInputEditor({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTokenInputEditor>>) {
  return (
    <UiTokenInputEditor
      className={cn(
        `max-h-40 min-h-(--control-h-xl) w-full overflow-y-auto text-sm break-words whitespace-pre-wrap text-foreground outline-none data-empty:before:text-faint-foreground data-empty:before:content-[attr(aria-placeholder)]`,
        className,
      )}
      {...props}
    />
  )
}

export function TokenInputToken({ className, ...props }: ClassNameProp<ComponentProps<typeof UiTokenInputToken>>) {
  return <UiTokenInputToken className={cn(`rounded-sm bg-foreground/10 px-(--inset-sm) font-medium`, className)} {...props} />
}
