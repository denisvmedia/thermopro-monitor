package uk.vojt.denis.thermopro.monitor

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.assertDoesNotExist
import androidx.compose.ui.test.assertExists
import androidx.compose.ui.test.click
import androidx.compose.ui.test.isDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import org.junit.Rule
import org.junit.Test

class PlanEditorTest {
    @get:Rule val app = createAndroidComposeRule<MainActivity>()

    @Test
    fun exampleRoomCanBeDrawnUndoneAndSaved() {
        app.onNodeWithText("Explore the example home").performClick()
        waitFor("Temperature")
        app.onNodeWithText("Edit plan").performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithContentDescription("Plan drawing").fetchSemanticsNodes().isNotEmpty()
        }
        app.onRoot().saveScreenshot(app.activity.filesDir, "plan-editor.png")

        app.onNodeWithText("Draw room").performClick()
        app.onNodeWithText("Snap").performClick()
        app.onNodeWithContentDescription("Plan drawing").performTouchInput {
            val left = width * 0.44f
            val right = width * 0.57f
            val top = height * 0.37f
            val bottom = height * 0.56f
            click(Offset(left, top))
            click(Offset(right, top))
            click(Offset(right, bottom))
            click(Offset(left, bottom))
        }
        app.onNodeWithText("New room name").performScrollTo().performTextReplacement("Reading nook")
        app.onNodeWithText("Finish room").performScrollTo().performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Finish room").fetchSemanticsNodes().isEmpty()
        }
        waitFor("Reading nook")
        val undo = app.onNodeWithText("Undo")
        if (!undo.isDisplayed()) undo.performScrollTo()
        undo.performClick()
        app.waitUntil(20_000) {
            app.onAllNodesWithText("Reading nook").fetchSemanticsNodes().isEmpty()
        }
        app.onNodeWithText("Redo").performClick()
        waitFor("Reading nook")
        app.onNodeWithText("Apply").performClick()
        waitFor("Edit plan")
        app.onNodeWithContentDescription("Plan drawing").assertDoesNotExist()
        app.onNodeWithText("Edit plan").performClick()
        waitFor("Reading nook")
        app.onNodeWithText("Reading nook").assertExists()
    }

    private fun waitFor(text: String) {
        app.waitUntil(20_000) {
            app.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()
        }
    }
}
