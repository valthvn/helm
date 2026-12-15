import { Image } from "react-native";

const LOGO = require("../../assets/helm-logo.png");

/** The Helm app icon, the same image the desktop sidebar shows as its logo. */
export function UpcomputerLogo(props: { readonly size: number }) {
  return (
    <Image
      accessibilityLabel="Helm"
      source={LOGO}
      style={{ width: props.size, height: props.size }}
    />
  );
}
