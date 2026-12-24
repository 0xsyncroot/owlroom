import { useLayoutEffect, type ComponentProps } from "react";
import { LazyFactoryView, lazyView } from "../factory/lazyView";
import styles from "./ChatPanel.module.css";

// The chat of agents that aren't Claude Code, with its own message box and
// transcript. Most people never open one, so it loads with the first.
const View = lazyView(() => import("./ChatPanelSessionView").then((m) => m.ChatPanelSessionView));
const VIEWS = [View];

type OtherAgentChatProps = ComponentProps<typeof View> & {
  /** It is on screen: its elements exist from here on. */
  onShown: () => void;
};

export function OtherAgentChat({ onShown, ...props }: OtherAgentChatProps) {
  return (
    <LazyFactoryView
      views={VIEWS}
      fallback={<div className={styles.loadingShell} aria-hidden="true" />}
    >
      <View {...props} />
      <Shown onShown={onShown} />
    </LazyFactoryView>
  );
}

function Shown({ onShown }: { onShown: () => void }) {
  useLayoutEffect(onShown, [onShown]);
  return null;
}
