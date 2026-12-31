import type { GlobalThemeOverrides } from 'naive-ui'

const common = {
    fontFamily: 'Lato, system-ui, -apple-system, "Microsoft YaHei", "PingFang SC", sans-serif',
    fontFamilyMono: '"Source Code Pro", ui-monospace, monospace',
    fontWeightStrong: '600',
    borderRadius: '6px',
    borderRadiusSmall: '3px',
    heightMedium: '36px',
}

export const archiveTheme: GlobalThemeOverrides = {
    common: {
        ...common,
        primaryColor: '#006a37',
        primaryColorHover: '#087744',
        primaryColorPressed: '#004d27',
        primaryColorSuppl: '#087744',
        bodyColor: '#fafafc',
        cardColor: '#ffffff',
        textColor1: '#1f2225',
        textColor2: '#1f2225',
        textColor3: '#5c626b',
        borderColor: '#e0e0e6',
        dividerColor: '#e0e0e6',
        infoColor: '#2080f0',
        successColor: '#006a37',
        warningColor: '#b26a00',
        errorColor: '#ba1a1a',
    },
    Button: { borderRadiusMedium: '3px', borderRadiusSmall: '3px', textColorPrimary: '#ffffff' },
    Form: { labelPaddingVertical: '0 0 4px 0' },
    Input: { borderRadius: '3px', placeholderColor: '#5c626b' },
    InternalSelection: { borderRadius: '3px', placeholderColor: '#5c626b' },
    List: { colorHover: '#f7f7fa' },
}

export const darkArchiveTheme: GlobalThemeOverrides = {
    common: {
        ...common,
        primaryColor: '#63e2b7',
        primaryColorHover: '#8beac8',
        primaryColorPressed: '#48cda2',
        primaryColorSuppl: '#8beac8',
        bodyColor: '#101014',
        cardColor: '#18181c',
        textColor1: '#e6e6ea',
        textColor2: '#e6e6ea',
        textColor3: '#a1a1aa',
        borderColor: '#2e2e33',
        dividerColor: '#2e2e33',
        errorColor: '#e88080',
    },
    Button: {
        borderRadiusMedium: '3px',
        borderRadiusSmall: '3px',
        textColorPrimary: '#00391b',
        border: '1px solid #44444d',
    },
    Form: { labelPaddingVertical: '0 0 4px 0' },
    Input: {
        borderRadius: '3px',
        placeholderColor: '#a1a1aa',
        border: '1px solid #44444d',
        color: '#18181c',
    },
    InternalSelection: {
        borderRadius: '3px',
        placeholderColor: '#a1a1aa',
        border: '1px solid #44444d',
        color: '#18181c',
    },
    List: { colorHover: '#1e1e22' },
}
