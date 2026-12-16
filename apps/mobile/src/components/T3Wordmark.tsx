import type { ColorValue } from "react-native";
import Svg, { Path } from "react-native-svg";
import { withUniwind } from "uniwind";

const ThemedPath = withUniwind(Path);

/**
 * Helm: the lighthouse mark stands in for upstream's T3 wordmark. The
 * file and component keep upstream's name so merges stay cheap.
 */
const HELM_MARK_PATH =
  "M13.1,7.3L22,2.8L22,5.4ZM13.1,8.2L22,9.7L22,12.4ZM8.9,7.6L2.5,4.8L2.5,6.3ZM8.2,6.5C9,4.2 10.1,3.5 11,3.35C11.9,3.5 13,4.2 13.8,6.5ZM10.65,2.4L11.35,2.4L11.35,3.6L10.65,3.6ZM11,1.4A0.7,0.7 0 1,1 11,2.8A0.7,0.7 0 1,1 11,1.4ZM9.7,6.4L12.3,6.4Q12.8,6.4 12.8,6.9L12.8,8.8Q12.8,9.3 12.3,9.3L9.7,9.3Q9.2,9.3 9.2,8.8L9.2,6.9Q9.2,6.4 9.7,6.4ZM7.4,9.6L14.6,9.6Q15,9.6 15,10Q15,10.4 14.6,10.4L7.4,10.4Q7,10.4 7,10Q7,9.6 7.4,9.6ZM9.1,10.75L12.9,10.75L15.1,21.3L6.9,21.3ZM8,16L14,16L14.1,16.6L7.9,16.6ZM7.42,18.8L14.58,18.8L14.7,19.4L7.3,19.4ZM6.3,21.6L15.7,21.6Q16.3,21.6 16.3,22.2Q16.3,22.8 15.7,22.8L6.3,22.8Q5.7,22.8 5.7,22.2Q5.7,21.6 6.3,21.6Z";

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
