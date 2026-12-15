package uk.vojt.denis.thermopro.monitor

import android.view.accessibility.AccessibilityNodeInfo
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertTrue

@OptIn(ExperimentalTestApi::class)
internal fun ComposeTestRule.awaitSystemAccessibilityNode(
    description: String,
    matches: (AccessibilityNodeInfo) -> Boolean,
): AccessibilityNodeInfo {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    val packageName = instrumentation.targetContext.packageName
    val automation = instrumentation.uiAutomation
    var match: AccessibilityNodeInfo? = null
    waitUntil(description, timeoutMillis = 20_000) {
        match = automation.rootInActiveWindow?.findNode {
            it.isVisibleToUser && it.packageName?.toString() == packageName && matches(it)
        }
        match != null
    }
    return checkNotNull(match)
}

internal fun ComposeTestRule.performSystemAccessibilityAction(description: String, label: String) {
    val node = awaitSystemAccessibilityNode("$description exposes $label") {
        it.contentDescription?.toString() == description && it.refresh() && it.hasAction(label)
    }
    val action = node.actionList.first { it.label?.toString() == label }
    assertTrue("Android did not perform $label on $description", node.performAction(action.id))
    waitForIdle()
}

private fun AccessibilityNodeInfo.hasAction(label: String) = actionList.any { it.label?.toString() == label }

private fun AccessibilityNodeInfo.findNode(matches: (AccessibilityNodeInfo) -> Boolean): AccessibilityNodeInfo? {
    if (matches(this)) return this
    for (index in 0 until childCount) {
        getChild(index)?.findNode(matches)?.let { return it }
    }
    return null
}
