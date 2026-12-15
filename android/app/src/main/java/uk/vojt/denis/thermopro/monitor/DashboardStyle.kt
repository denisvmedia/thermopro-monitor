package uk.vojt.denis.thermopro.monitor

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color

// The night palette matches the web dashboard. Light mode keeps the same accents and hierarchy.
internal val dashboardNight = darkColorScheme(
    primary = Color(0xff5cc8ff), onPrimary = Color(0xff0e1622),
    secondary = Color(0xff6fe0b0), onSecondary = Color(0xff0e1622),
    background = Color(0xff0e1622), onBackground = Color(0xffeaf1fb),
    surface = Color(0xff152131), onSurface = Color(0xffeaf1fb),
    surfaceVariant = Color(0xff1b2a3d), onSurfaceVariant = Color(0xff8ea3bd),
    surfaceContainer = Color(0xff1b2a3d), outline = Color(0xff5b7089), outlineVariant = Color(0xff263a52),
    primaryContainer = Color(0xff263a52), onPrimaryContainer = Color(0xffeaf1fb),
    secondaryContainer = Color(0xff1b2a3d), onSecondaryContainer = Color(0xffeaf1fb),
    error = Color(0xffff5d6c),
)

internal val dashboardDay = lightColorScheme(
    primary = Color(0xff176181), secondary = Color(0xff22694f),
    background = Color(0xffeef3f8), onBackground = Color(0xff152131),
    surface = Color(0xfffafcff), onSurface = Color(0xff152131),
    surfaceVariant = Color(0xffe4edf7), onSurfaceVariant = Color(0xff4b5d73),
    surfaceContainer = Color(0xffe4edf7), outline = Color(0xff68809b), outlineVariant = Color(0xffc7d6e5),
    primaryContainer = Color(0xffd5e8f5), onPrimaryContainer = Color(0xff173448),
    secondaryContainer = Color(0xffe4edf7), onSecondaryContainer = Color(0xff152131),
)
