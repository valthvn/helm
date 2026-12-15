import type { ColorValue } from "react-native";
import Svg, { Path } from "react-native-svg";
import { withUniwind } from "uniwind";

const ThemedPath = withUniwind(Path);

/**
 * Helm: the ship-wheel monogram stands in for upstream's T3 wordmark. The
 * file and component keep upstream's name so merges stay cheap.
 */
const HELM_MARK_PATH =
  "M4.80,12.00A7.20,7.20 0 1,1 19.20,12.00A7.20,7.20 0 1,1 4.80,12.00ZM6.16,12.00A5.84,5.84 0 1,0 17.84,12.00A5.84,5.84 0 1,0 6.16,12.00ZM18.46,15.23L20.86,16.22L21.25,15.28L18.85,14.28ZM14.28,18.85L15.28,21.25L16.22,20.86L15.23,18.46ZM8.77,18.46L7.78,20.86L8.72,21.25L9.72,18.85ZM5.15,14.28L2.75,15.28L3.14,16.22L5.54,15.23ZM5.54,8.77L3.14,7.78L2.75,8.72L5.15,9.72ZM9.72,5.15L8.72,2.75L7.78,3.14L8.77,5.54ZM15.23,5.54L16.22,3.14L15.28,2.75L14.28,5.15ZM18.85,9.72L21.25,8.72L20.86,7.78L18.46,8.77ZM8.20,8.34L10.17,8.34L10.17,12.00L13.55,12.00L13.55,8.34L15.52,8.34L15.52,15.66L13.55,15.66L13.55,13.69L10.17,13.69L10.17,15.66L8.20,15.66Z";

export function T3Wordmark(props: {
  readonly height: number;
  readonly color?: ColorValue;
  readonly colorClassName?: string;
}) {
  return (
    <Svg accessibilityLabel="Helm" height={props.height} width={props.height} viewBox="0 0 24 24">
      <ThemedPath
        d={HELM_MARK_PATH}
        fillRule="evenodd"
        color={props.color}
        colorClassName={props.colorClassName}
        fill="currentColor"
      />
    </Svg>
  );
}
