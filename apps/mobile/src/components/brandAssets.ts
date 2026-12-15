import Constants from "expo-constants";

const appVariant = Constants.expoConfig?.extra?.appVariant;

export const T3_CODE_BRAND_MARK_SOURCE =
  appVariant === "development"
    ? require("../../../../assets/dev/helm-blueprint-ios-1024.png")
    : appVariant === "preview"
      ? require("../../../../assets/dev/helm-blueprint-ios-1024.png")
      : require("../../../../assets/prod/helm-ios-1024.png");
