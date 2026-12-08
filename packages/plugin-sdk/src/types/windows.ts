import type { FC } from 'react';

import type { NuclearPluginAPI } from '../api';

/** Structural subset of Tauri's window options; the SDK does not depend on Tauri. */
export type WindowOptions = {
  title?: string;
  width?: number;
  height?: number;
  x?: number;
  y?: number;
  minWidth?: number;
  minHeight?: number;
  maxWidth?: number;
  maxHeight?: number;
  resizable?: boolean;
  fullscreen?: boolean;
  decorations?: boolean;
  transparent?: boolean;
  alwaysOnTop?: boolean;
  center?: boolean;
  visible?: boolean;
  [key: string]: unknown;
};

export type OpenWindowRequest<Params = unknown> = {
  options?: WindowOptions;
  params?: Params;
};

export type WindowMessageListener<Message = unknown> = (
  message: Message,
) => void;

export type WindowMessenger<Outgoing, Incoming> = {
  send(message: Outgoing): void;
  listen(listener: WindowMessageListener<Incoming>): () => void;
};

export type CurrentWindow<
  ToWindow = unknown,
  FromWindow = unknown,
> = WindowMessenger<FromWindow, ToWindow> & {
  close(): void;
};

export type WindowHandle<
  ToWindow = unknown,
  FromWindow = unknown,
> = WindowMessenger<ToWindow, FromWindow> & {
  windowId: string;
  close(): void;
  onClose(listener: () => void): () => void;
};

export type WindowComponentProps<
  Params = unknown,
  ToWindow = unknown,
  FromWindow = unknown,
> = {
  windowId: string;
  params: Params;
  currentWindow: CurrentWindow<ToWindow, FromWindow>;
  api: NuclearPluginAPI;
};

export type WindowComponent<
  Params = unknown,
  ToWindow = unknown,
  FromWindow = unknown,
> = FC<WindowComponentProps<Params, ToWindow, FromWindow>>;

export type WindowsHost = {
  register(windowId: string, component: WindowComponent): void;
  open(windowId: string, request: OpenWindowRequest): Promise<WindowHandle>;
  send(windowId: string, message: unknown): void;
  close(windowId: string): Promise<void>;
};
