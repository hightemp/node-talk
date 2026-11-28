package org.nodetalk.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WebViewCheckTest {
    @Test
    fun readsTheMajorVersion() {
        assertEquals(111, WebViewCheck.major("111.0.5563.116"))
        assertEquals(69, WebViewCheck.major(" 69.0.3497.100 "))
        assertNull(WebViewCheck.major(""))
        assertNull(WebViewCheck.major("beta"))
        assertNull(WebViewCheck.major(null))
    }

    @Test
    fun oldEnginesAreRefusedUnknownOnesAllowed() {
        assertFalse(WebViewCheck.supported("69.0.3497.100"))
        assertFalse(WebViewCheck.supported("110.0.5481.153"))
        assertTrue(WebViewCheck.supported("111.0.5563.116"))
        assertTrue(WebViewCheck.supported("131.0.6778.39"))
        assertTrue("no version info", WebViewCheck.supported(""))
    }
}
