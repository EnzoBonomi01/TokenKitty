import { Composition } from "remotion";
import { DesktopDemo, DEMO_FRAMES } from "./DesktopDemo";
import "@fontsource/inter/400.css";
import "@fontsource/inter/500.css";
import "@fontsource/inter/600.css";
import "@fontsource/inter/700.css";

export const Root: React.FC = () => (
  <Composition
    id="DesktopDemo"
    component={DesktopDemo}
    durationInFrames={DEMO_FRAMES}
    fps={30}
    width={1920}
    height={1080}
  />
);
