import { useEffect, useRef, useState } from "react";
import { eventsUrl } from "../api";
import type {
  ConnectionStatus,
  RealtimeEventData,
  RealtimeEventName,
} from "../types";

const EVENT_NAMES: RealtimeEventName[] = [
  "conversation_created",
  "conversation_updated",
  "conversation_deleted",
  "messages_replaced",
  "chat_task_event",
  "workspace_changed",
];

export function useRealtime(
  enabled: boolean,
  onEvent: (name: Exclude<RealtimeEventName, "chat_task_event">, data: RealtimeEventData) => void,
  onTaskEvent: (raw: string) => void,
  onGap: (reconnected: boolean) => void,
): ConnectionStatus {
  const handlerRef = useRef({ onEvent, onTaskEvent, onGap });
  const [status, setStatus] = useState<ConnectionStatus>("connecting");

  useEffect(() => {
    handlerRef.current = { onEvent, onTaskEvent, onGap };
  }, [onEvent, onTaskEvent, onGap]);

  useEffect(() => {
    if (!enabled) {
      setStatus("connecting");
      return undefined;
    }
    const source = new EventSource(eventsUrl());
    setStatus("connecting");
    let interrupted = false;
    source.onopen = () => {
      setStatus("online");
      if (!interrupted) return;
      interrupted = false;
      handlerRef.current.onGap(true);
    };
    source.onerror = () => {
      setStatus("offline");
      if (interrupted) return;
      interrupted = true;
      handlerRef.current.onGap(false);
    };

    const listeners = EVENT_NAMES.map((name) => {
      const listener = (event: MessageEvent<string>) => {
        if (interrupted) return;
        try {
          // Retain the raw envelope so the gate can reject duplicate keys.
          if (name === "chat_task_event") handlerRef.current.onTaskEvent(event.data);
          else handlerRef.current.onEvent(name, JSON.parse(event.data) as RealtimeEventData);
        } catch {
          // Ignore malformed server events and keep the realtime channel alive.
        }
      };
      source.addEventListener(name, listener as EventListener);
      return [name, listener] as const;
    });

    return () => {
      listeners.forEach(([name, listener]) => {
        source.removeEventListener(name, listener as EventListener);
      });
      source.onopen = null;
      source.onerror = null;
      source.close();
    };
  }, [enabled]);

  return status;
}
