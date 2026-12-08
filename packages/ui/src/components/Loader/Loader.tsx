import { cva, VariantProps } from 'class-variance-authority';
import { FC } from 'react';

import { cn } from '../../utils';

const loaderVariants = cva('animate-pulse rounded-full bg-current/70', {
  variants: {
    size: {
      default: 'size-5',
      sm: 'size-3.5',
      lg: 'size-7',
      xl: 'size-10',
    },
  },
  defaultVariants: {
    size: 'default',
  },
});

type LoaderProps = {
  'data-testid'?: string;
  className?: string;
} & VariantProps<typeof loaderVariants>;

export const Loader: FC<LoaderProps> = ({
  size,
  className,
  'data-testid': dataTestId = 'loader',
}) => (
  <span
    data-testid={dataTestId}
    className={cn(loaderVariants({ size }), className)}
  />
);
