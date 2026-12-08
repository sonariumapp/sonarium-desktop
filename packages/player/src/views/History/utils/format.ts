import { DateTime } from 'luxon';

export const formatHour = (hour: number): string =>
  DateTime.fromObject({ hour }).toLocaleString(DateTime.TIME_SIMPLE);
