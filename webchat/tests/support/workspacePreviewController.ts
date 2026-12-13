import type { ContextPane } from "../../src/components/ContextPane";
import { workspacePreviewController } from "../../src/workspacePreview.ts";
import type { PreviewEntry } from "../contracts/workspacePreview";

type Controller = ReturnType<typeof workspacePreviewController>;
type MatchesPane<T extends Parameters<typeof ContextPane>[0]> = T;
export type ControllerPane = MatchesPane<NonNullable<ReturnType<Controller["snapshot"]>>["pane"]>;

// Preserve the original disabled-editor tests without a second request engine.
// Only these legacy tests need the old external caption and text fields.
export function readonlyPreview(directory: string, entries: readonly PreviewEntry[]) {
  const controller = workspacePreviewController(directory, entries);
  const initial = controller.snapshot()!;
  const empty = { ...initial, pane: { ...initial.pane, workspaceItems: [] } };
  function snapshot() {
    const { kind, pane } = controller.snapshot() ?? empty;
    const { workspacePreview, ...legacy } = pane;
    return {
      kind, caption: workspacePreview.caption ?? "",
      pane: {
        ...legacy, workspaceContent: workspacePreview.text ?? "",
        workspaceFileIssue: workspacePreview.issue ?? "",
      },
    };
  }
  return Object.freeze({ snapshot, close: controller.close });
}
