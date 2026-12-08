import { Button as HeadlessButton } from '@headlessui/react';
import { cva, type VariantProps } from 'class-variance-authority';
import { ComponentPropsWithoutRef, forwardRef } from 'react';

import { cn } from '../../utils';

// The press-in (button sinks into its own offset shadow) is the signature
// interaction of the brutalist button. It ships twice on purpose: hover: for
// pointer devices and active: for touch, because Tailwind v4 gates hover:
// behind @media (hover: hover) and Android WebView never fires it, which left
// every button without press feedback on phones.
const pressIn =
  'hover:translate-x-shadow-x hover:translate-y-shadow-y hover:shadow-none active:translate-x-shadow-x active:translate-y-shadow-y active:shadow-none';

const buttonVariants = cva(
  'inline-flex cursor-pointer items-center rounded-md whitespace-nowrap transition-all outline-none disabled:cursor-not-allowed disabled:opacity-50',
  {
    variants: {
      variant: {
        default: `surface-primary border-border shadow-shadow border-(length:--border-width) ${pressIn}`,
        secondary: `surface-background border-border shadow-shadow border-(length:--border-width) ${pressIn}`,
        tertiary: `surface-muted border-border shadow-shadow border-(length:--border-width) ${pressIn}`,
        noShadow:
          'surface-primary border-border border-(length:--border-width)',
        text: '',
        ghost: 'hover:bg-foreground/10 border border-current',
      },
      // Phone sizes meet the 44px tap-target minimum (R-03); desktop keeps
      // its denser sizes.
      size: {
        default: 'h-10 px-4 py-2 max-md:h-11',
        sm: 'h-9 px-3 max-md:h-11',
        xs: 'h-8 px-2 text-sm max-md:h-11',
        lg: 'h-11 px-8',
        icon: 'size-10 justify-center max-md:size-11',
        'icon-sm': 'size-8 justify-center max-md:size-11',
        flexible: 'h-auto',
      },
      intent: {
        danger: 'surface-accent-red',
      },
    },
    defaultVariants: {
      variant: 'default',
      size: 'default',
    },
  },
);

type ButtonProps = ComponentPropsWithoutRef<'button'> &
  VariantProps<typeof buttonVariants>;

export const Button = forwardRef<HTMLElement, ButtonProps>(function Button(
  { variant, size, intent, className, children, type, ...rest },
  ref,
) {
  return (
    <HeadlessButton
      as="button"
      ref={ref}
      className={cn(buttonVariants({ variant, size, intent, className }))}
      type={type ?? 'button'}
      {...rest}
    >
      {children}
    </HeadlessButton>
  );
});
