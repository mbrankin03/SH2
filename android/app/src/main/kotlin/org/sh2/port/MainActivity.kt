package org.sh2.port

import android.app.NativeActivity
import android.os.Bundle
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager

/**
 * Single-screen Android NativeActivity host for Silent Hill 2 Open Port (`SH2-7`).
 *
 * Loads `libsh2_app.so` and forwards hardware gamepad `KeyEvent` and `MotionEvent` callbacks
 * into Rust (`crates/sh2-app/src/android_jni.rs`) for `gamepad::android_backend::AndroidGamepadState`.
 * Secondary AYN Thor `Presentation` display support is intentionally deferred to `SH2-300`.
 */
class MainActivity : NativeActivity() {

    companion object {
        init {
            System.loadLibrary("sh2_app")
        }

        private fun isControllerSource(source: Int): Boolean {
            return (source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD ||
                (source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK ||
                (source and InputDevice.SOURCE_DPAD) == InputDevice.SOURCE_DPAD
        }

        private fun isGamepadKeyCode(keyCode: Int): Boolean {
            return KeyEvent.isGamepadButton(keyCode) ||
                keyCode == KeyEvent.KEYCODE_DPAD_UP ||
                keyCode == KeyEvent.KEYCODE_DPAD_DOWN ||
                keyCode == KeyEvent.KEYCODE_DPAD_LEFT ||
                keyCode == KeyEvent.KEYCODE_DPAD_RIGHT
        }
    }

    private external fun nativeOnKeyEvent(keyCode: Int, pressed: Boolean): Boolean

    private external fun nativeOnMotionEvent(
        axisX: Float,
        axisY: Float,
        axisZ: Float,
        axisRz: Float,
        hatX: Float,
        hatY: Float,
        lTrigger: Float,
        rTrigger: Float,
    )

    private external fun nativeClearGamepadState()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        hideSystemBars()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            hideSystemBars()
        } else {
            nativeClearGamepadState()
        }
    }

    override fun onPause() {
        nativeClearGamepadState()
        super.onPause()
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (isControllerSource(event.source) &&
            (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP)
        ) {
            if (event.repeatCount == 0) {
                val pressed = event.action == KeyEvent.ACTION_DOWN
                if (nativeOnKeyEvent(event.keyCode, pressed)) {
                    return true
                }
            } else if (event.action == KeyEvent.ACTION_DOWN && isGamepadKeyCode(event.keyCode)) {
                // Consume OS key repeats only for recognized gamepad/D-pad buttons so system
                // keys (Volume/Power/Back) always retain native Android repeat behavior.
                return true
            }
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        val isJoystick =
            (event.source and InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK ||
                (event.source and InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
        if (isJoystick && event.action == MotionEvent.ACTION_MOVE) {
            val axisX = event.getAxisValue(MotionEvent.AXIS_X)
            val axisY = event.getAxisValue(MotionEvent.AXIS_Y)
            val rawZ = event.getAxisValue(MotionEvent.AXIS_Z)
            val axisZ = if (rawZ != 0f) rawZ else event.getAxisValue(MotionEvent.AXIS_RX)
            val rawRz = event.getAxisValue(MotionEvent.AXIS_RZ)
            val axisRz = if (rawRz != 0f) rawRz else event.getAxisValue(MotionEvent.AXIS_RY)
            val hatX = event.getAxisValue(MotionEvent.AXIS_HAT_X)
            val hatY = event.getAxisValue(MotionEvent.AXIS_HAT_Y)
            val lTrigger = maxOf(
                event.getAxisValue(MotionEvent.AXIS_LTRIGGER),
                event.getAxisValue(MotionEvent.AXIS_BRAKE),
            )
            val rTrigger = maxOf(
                event.getAxisValue(MotionEvent.AXIS_RTRIGGER),
                event.getAxisValue(MotionEvent.AXIS_GAS),
            )
            nativeOnMotionEvent(axisX, axisY, axisZ, axisRz, hatX, hatY, lTrigger, rTrigger)
            return true
        }
        return super.dispatchGenericMotionEvent(event)
    }

    private fun hideSystemBars() {
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            window.insetsController?.let { controller ->
                controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                controller.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        }
    }
}
