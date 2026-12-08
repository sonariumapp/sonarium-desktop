import { createFileRoute } from '@tanstack/react-router';
import { z } from 'zod';

import { Search } from '../views/Search/Search';

// No min(1) here: the dashboard "Search Music" button navigates here with
// no params, and an empty default must be valid or the route throws a
// ZodError and takes the whole tree down with it.
export const searchParamsSchema = z.object({
  q: z.string().default(''),
});

export const Route = createFileRoute('/search')({
  component: Search,
  validateSearch: searchParamsSchema,
});
