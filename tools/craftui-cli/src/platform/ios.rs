use crate::manifest::{AppManifest, xml_escape};
use craftui_core::{CraftError, Result};
use std::path::Path;

#[allow(dead_code)]
pub fn emit_ios_template(out_dir: &Path, app_name: &str, rust_lib_name: &str) -> Result<()> {
    emit_ios_template_with_manifest(out_dir, app_name, rust_lib_name, None)
}

pub fn emit_ios_template_with_manifest(
    out_dir: &Path,
    app_name: &str,
    rust_lib_name: &str,
    manifest_opt: Option<&AppManifest>,
) -> Result<()> {
    std::fs::create_dir_all(out_dir)
        .map_err(|e| CraftError::Platform(format!("failed creating ios dirs: {e}")))?;

    let effective_manifest = manifest_opt
        .cloned()
        .unwrap_or_else(|| AppManifest::with_app(app_name, AppManifest::sanitize_id(app_name)));

    let header = r#"#ifndef CRAFTUI_IOS_H
#define CRAFTUI_IOS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct IosAppHost IosAppHost;

typedef struct {
    void *ca_metal_layer;
    float width_pt;
    float height_pt;
    float contents_scale;
} IosMetalLayerDescriptor;

typedef void (*IosBuildUiCallback)(IosAppHost *host, void *user_data);

IosAppHost *craftui_ios_app_create(float width_pt, float height_pt, float scale_factor);
IosAppHost *craftui_ios_app_launch(IosMetalLayerDescriptor layer, IosBuildUiCallback build, void *user_data);
int32_t craftui_ios_app_attach_metal(IosAppHost *app, IosMetalLayerDescriptor layer);
const char *craftui_ios_app_last_error(const IosAppHost *app);
void craftui_ios_app_clear_error(IosAppHost *app);
void craftui_ios_app_destroy(IosAppHost *app);
void craftui_ios_app_resize(IosAppHost *app, float width_pt, float height_pt, float scale_factor);
void craftui_ios_app_set_safe_area(IosAppHost *app, float top, float right, float bottom, float left);
void craftui_ios_app_set_keyboard(IosAppHost *app, float overlap_height_pt, bool visible);
bool craftui_ios_app_touch(IosAppHost *app, uint64_t touch_id, uint8_t phase, float x_pt, float y_pt, uint64_t timestamp_ms);
bool craftui_ios_app_insert_text(IosAppHost *app, const uint8_t *utf8_ptr, size_t utf8_len);
bool craftui_ios_app_set_marked_text(IosAppHost *app, const uint8_t *utf8_ptr, size_t utf8_len, size_t cursor_end);
bool craftui_ios_app_delete_backward(IosAppHost *app);
uint8_t craftui_ios_app_tick(IosAppHost *app, float dt_sec);

uint8_t craftui_ios_app_permission_status_from_key(const IosAppHost *app, const uint8_t *key_ptr, size_t key_len);
void craftui_ios_app_set_permission_status(IosAppHost *app, const uint8_t *key_ptr, size_t key_len, uint8_t status_code);
void craftui_ios_app_deliver_permission_result(IosAppHost *app, uint64_t request_id, const uint8_t *key_ptr, size_t key_len, uint8_t status_code, bool rationale);
void craftui_ios_app_deliver_method_channel_result(IosAppHost *app, uint64_t request_id, bool ok, const uint8_t *payload_ptr, size_t payload_len);
int32_t craftui_ios_app_poll_command_json(IosAppHost *app, uint8_t *out_buf, size_t out_cap);
void craftui_ios_app_push_lifecycle(IosAppHost *app, uint8_t event_code);
void craftui_ios_app_set_network_status(IosAppHost *app, uint8_t network_code);
void craftui_ios_app_set_battery(IosAppHost *app, int16_t level_pct, bool charging);
void craftui_ios_app_hydrate_secret(IosAppHost *app, const uint8_t *key_ptr, size_t key_len, const uint8_t *val_ptr, size_t val_len);
void craftui_ios_app_deliver_file_dialog_result(IosAppHost *app, uint64_t request_id, const uint8_t *paths_json_ptr, size_t paths_json_len);
bool craftui_ios_app_needs_display_link(const IosAppHost *app, bool animating);
int32_t craftui_ios_app_a11y_snapshot_json(const IosAppHost *app, uint8_t *out_buf, size_t out_cap);
bool craftui_ios_app_a11y_activate(IosAppHost *app, uint64_t node_id);
bool craftui_ios_app_a11y_focus(IosAppHost *app, uint64_t node_id);
void craftui_ios_app_push_media_state(IosAppHost *app, uint64_t player_id, float position_secs, float duration_secs, bool playing, bool buffering);

#ifdef __cplusplus
}
#endif

#endif
"#;

    let permissions_swift = r#"import AVFoundation
import Contacts
import CoreBluetooth
import CoreLocation
import CoreMotion
import EventKit
import Foundation
import LocalAuthentication
import Photos
import Security
import UIKit
import UserNotifications

enum CraftUIPermissionCode: UInt8 {
    case notDetermined = 0
    case granted = 1
    case denied = 2
    case permanentlyDenied = 3
    case restricted = 4
    case limited = 5
    case provisional = 6
    case unsupported = 7
}

final class CraftUIPermissionBroker: NSObject, CLLocationManagerDelegate, CBCentralManagerDelegate {
    private var locationManager: CLLocationManager?
    private var pendingLocationCompletions: [((CraftUIPermissionCode) -> Void)] = []
    private var bluetoothManager: CBCentralManager?
    private var pendingBluetoothCompletions: [((CraftUIPermissionCode) -> Void)] = []

    func pushStatus(_ code: CraftUIPermissionCode, forKey key: String, app: OpaquePointer) {
        var bytes = Array(key.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            craftui_ios_app_set_permission_status(app, buf.baseAddress, buf.count, code.rawValue)
        }
    }

    func deliverResult(requestId: UInt64, key: String, code: CraftUIPermissionCode, rationale: Bool = false, app: OpaquePointer) {
        var bytes = Array(key.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            craftui_ios_app_deliver_permission_result(app, requestId, buf.baseAddress, buf.count, code.rawValue, rationale)
        }
    }

    func requestPermission(requestId: UInt64, key: String, app: OpaquePointer) {
        switch key {
        case "camera":
            AVCaptureDevice.requestAccess(for: .video) { granted in
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                }
            }
        case "microphone":
            AVCaptureDevice.requestAccess(for: .audio) { granted in
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                }
            }
        case "notifications":
            UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .badge, .sound]) { granted, _ in
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                }
            }
        case "photos", "videos":
            PHPhotoLibrary.requestAuthorization(for: .readWrite) { status in
                let code: CraftUIPermissionCode = switch status {
                case .authorized: .granted
                case .limited: .limited
                case .restricted: .restricted
                case .denied: .permanentlyDenied
                default: .notDetermined
                }
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: code, app: app)
                }
            }
        case "photos_add_only":
            PHPhotoLibrary.requestAuthorization(for: .addOnly) { status in
                let code: CraftUIPermissionCode = status == .authorized ? .granted : .denied
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: code, app: app)
                }
            }
        case "location_when_in_use", "location_coarse":
            let mgr = locationManager ?? CLLocationManager()
            mgr.delegate = self
            locationManager = mgr
            let currentStatus: CLAuthorizationStatus
            if #available(iOS 14.0, *) {
                currentStatus = mgr.authorizationStatus
            } else {
                currentStatus = CLLocationManager.authorizationStatus()
            }
            if currentStatus != .notDetermined {
                let code: CraftUIPermissionCode = switch currentStatus {
                case .authorizedAlways, .authorizedWhenInUse: .granted
                case .denied: .permanentlyDenied
                case .restricted: .restricted
                default: .notDetermined
                }
                deliverResult(requestId: requestId, key: key, code: code, app: app)
                return
            }
            pendingLocationCompletions.append { code in
                self.deliverResult(requestId: requestId, key: key, code: code, app: app)
            }
            mgr.requestWhenInUseAuthorization()
        case "location_always":
            let mgr = locationManager ?? CLLocationManager()
            mgr.delegate = self
            locationManager = mgr
            let currentStatus: CLAuthorizationStatus
            if #available(iOS 14.0, *) {
                currentStatus = mgr.authorizationStatus
            } else {
                currentStatus = CLLocationManager.authorizationStatus()
            }
            if currentStatus == .authorizedAlways || currentStatus == .denied || currentStatus == .restricted {
                let code: CraftUIPermissionCode = switch currentStatus {
                case .authorizedAlways: .granted
                case .denied: .permanentlyDenied
                case .restricted: .restricted
                default: .notDetermined
                }
                deliverResult(requestId: requestId, key: key, code: code, app: app)
                return
            }
            pendingLocationCompletions.append { code in
                self.deliverResult(requestId: requestId, key: key, code: code, app: app)
            }
            mgr.requestAlwaysAuthorization()
        case "contacts":
            CNContactStore().requestAccess(for: .contacts) { granted, _ in
                DispatchQueue.main.async {
                    self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                }
            }
        case "calendar_read", "calendar_write":
            let store = EKEventStore()
            if #available(iOS 17.0, *) {
                store.requestFullAccessToEvents { granted, _ in
                    DispatchQueue.main.async {
                        self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                    }
                }
            } else {
                store.requestAccess(to: .event) { granted, _ in
                    DispatchQueue.main.async {
                        self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                    }
                }
            }
        case "biometrics":
            let ctx = LAContext()
            var err: NSError?
            if ctx.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &err) {
                ctx.evaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, localizedReason: "Authenticate with biometrics") { granted, _ in
                    DispatchQueue.main.async {
                        self.deliverResult(requestId: requestId, key: key, code: granted ? .granted : .denied, app: app)
                    }
                }
            } else {
                deliverResult(requestId: requestId, key: key, code: .unsupported, app: app)
            }
        case "bluetooth", "bluetooth_scan", "bluetooth_connect", "bluetooth_advertise":
            if #available(iOS 13.1, *) {
                let auth = CBCentralManager.authorization
                if auth == .allowedAlways {
                    deliverResult(requestId: requestId, key: key, code: .granted, app: app)
                    return
                } else if auth == .denied {
                    deliverResult(requestId: requestId, key: key, code: .permanentlyDenied, app: app)
                    return
                } else if auth == .restricted {
                    deliverResult(requestId: requestId, key: key, code: .restricted, app: app)
                    return
                }
            }
            pendingBluetoothCompletions.append { code in
                self.deliverResult(requestId: requestId, key: key, code: code, app: app)
            }
            if bluetoothManager == nil {
                bluetoothManager = CBCentralManager(delegate: self, queue: nil)
            }
        case "motion_activity", "sensors":
            let pedometer = CMPedometer()
            pedometer.queryPedometerData(from: Date().addingTimeInterval(-60), to: Date()) { _, error in
                DispatchQueue.main.async {
                    let code: CraftUIPermissionCode = (error == nil) ? .granted : .denied
                    self.deliverResult(requestId: requestId, key: key, code: code, app: app)
                }
            }
        default:
            deliverResult(requestId: requestId, key: key, code: .unsupported, app: app)
        }
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let code: CraftUIPermissionCode = switch manager.authorizationStatus {
        case .authorizedAlways, .authorizedWhenInUse: .granted
        case .denied: .permanentlyDenied
        case .restricted: .restricted
        default: .notDetermined
        }
        if code != .notDetermined {
            let completions = pendingLocationCompletions
            pendingLocationCompletions.removeAll()
            for completion in completions {
                completion(code)
            }
        }
    }

    func centralManagerDidUpdateState(_ central: CBCentralManager) {
        let code: CraftUIPermissionCode
        if #available(iOS 13.1, *) {
            code = switch CBCentralManager.authorization {
            case .allowedAlways: .granted
            case .denied: .permanentlyDenied
            case .restricted: .restricted
            case .notDetermined:
                switch central.state {
                case .poweredOn: .granted
                case .unauthorized: .permanentlyDenied
                case .unsupported: .unsupported
                default: .notDetermined
                }
            @unknown default: .notDetermined
            }
        } else {
            code = switch central.state {
            case .poweredOn: .granted
            case .unauthorized: .permanentlyDenied
            case .unsupported: .unsupported
            default: .notDetermined
            }
        }
        if code != .notDetermined {
            let completions = pendingBluetoothCompletions
            pendingBluetoothCompletions.removeAll()
            for completion in completions {
                completion(code)
            }
        }
    }

    func saveKeychainSecret(key: String, value: String) {
        guard let data = value.data(using: .utf8) else { return }
        let service = Bundle.main.bundleIdentifier ?? "dev.craftui.app"
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
            kSecValueData as String: data
        ]
        SecItemDelete(query as CFDictionary)
        SecItemAdd(query as CFDictionary, nil)
    }

    func deleteKeychainSecret(key: String) {
        let service = Bundle.main.bundleIdentifier ?? "dev.craftui.app"
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key
        ]
        SecItemDelete(query as CFDictionary)
    }

    func loadAllKeychainSecrets() -> [String: String] {
        let service = Bundle.main.bundleIdentifier ?? "dev.craftui.app"
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecReturnAttributes as String: true,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitAll
        ]
        var result: AnyObject?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let items = result as? [[String: Any]] else {
            return [:]
        }
        var out: [String: String] = [:]
        for item in items {
            if let key = item[kSecAttrAccount as String] as? String,
               let data = item[kSecValueData as String] as? Data,
               let val = String(data: data, encoding: .utf8) {
                out[key] = val
            }
        }
        return out
    }
}

final class CraftUIMethodChannelRouter: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
    private var pendingCameraRequestId: UInt64 = 0
    private var pendingCameraSource: String = "camera"
    private var pendingApp: OpaquePointer?
    private var mediaPlayers: [Int64: AVPlayer] = [:]
    private var mediaMuted: [Int64: Bool] = [:]
    private var mediaVolumes: [Int64: Float] = [:]

    func deliverResult(requestId: UInt64, ok: Bool, payload: [String: Any], app: OpaquePointer) {
        let jsonString: String
        if let data = try? JSONSerialization.data(withJSONObject: payload, options: []),
           let str = String(data: data, encoding: .utf8) {
            jsonString = str
        } else {
            jsonString = "{}"
        }
        var bytes = Array(jsonString.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            craftui_ios_app_deliver_method_channel_result(app, requestId, ok, buf.baseAddress, buf.count)
        }
    }

    func dispatch(
        requestId: UInt64,
        channel: String,
        method: String,
        args: [String: Any],
        presenter: UIViewController,
        app: OpaquePointer
    ) {
        switch channel {
        case "dev.craftui.camera":
            handleCamera(requestId: requestId, method: method, presenter: presenter, app: app)
        case "dev.craftui.biometrics":
            handleBiometrics(requestId: requestId, method: method, args: args, app: app)
        case "dev.craftui.notifications":
            handleNotifications(requestId: requestId, method: method, args: args, app: app)
        case "dev.craftui.url_launcher":
            handleUrlLauncher(requestId: requestId, method: method, args: args, app: app)
        case "dev.craftui.media":
            handleMedia(requestId: requestId, method: method, args: args, app: app)
        default:
            deliverResult(
                requestId: requestId,
                ok: false,
                payload: ["error": "unknown method channel: \(channel)"],
                app: app
            )
        }
    }

    private func handleCamera(requestId: UInt64, method: String, presenter: UIViewController, app: OpaquePointer) {
        if pendingCameraRequestId != 0 {
            deliverResult(
                requestId: requestId,
                ok: false,
                payload: ["error": "another camera or gallery request is already pending"],
                app: app
            )
            return
        }
        let sourceType: UIImagePickerController.SourceType
        let sourceName: String
        switch method {
        case "capturePhoto":
            sourceType = .camera
            sourceName = "camera"
        case "pickImage":
            sourceType = .photoLibrary
            sourceName = "gallery"
        default:
            deliverResult(requestId: requestId, ok: false, payload: ["error": "unknown camera method: \(method)"], app: app)
            return
        }
        guard UIImagePickerController.isSourceTypeAvailable(sourceType) else {
            deliverResult(
                requestId: requestId,
                ok: false,
                payload: ["error": "\(sourceName) unavailable on this device"],
                app: app
            )
            return
        }
        pendingCameraRequestId = requestId
        pendingCameraSource = sourceName
        pendingApp = app
        let picker = UIImagePickerController()
        picker.sourceType = sourceType
        picker.delegate = self
        if sourceType == .photoLibrary, let pop = picker.popoverPresentationController {
            pop.sourceView = presenter.view
            pop.sourceRect = CGRect(x: presenter.view.bounds.midX, y: presenter.view.bounds.midY, width: 1, height: 1)
            pop.permittedArrowDirections = []
        }
        presenter.present(picker, animated: true)
    }

    func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
        picker.dismiss(animated: true)
        guard pendingCameraRequestId != 0, let app = pendingApp else { return }
        let reqId = pendingCameraRequestId
        let src = pendingCameraSource
        pendingCameraRequestId = 0
        pendingApp = nil
        var uriString: Any = NSNull()
        if let imageUrl = info[.imageURL] as? URL {
            uriString = imageUrl.absoluteString
        } else if let image = info[.originalImage] as? UIImage,
                  let data = image.jpegData(compressionQuality: 0.9) {
            let tmpUrl = FileManager.default.temporaryDirectory.appendingPathComponent("craftui_\(Int(Date().timeIntervalSince1970 * 1000)).jpg")
            do {
                try data.write(to: tmpUrl)
                uriString = tmpUrl.absoluteString
            } catch {
                deliverResult(
                    requestId: reqId,
                    ok: false,
                    payload: ["error": error.localizedDescription],
                    app: app
                )
                return
            }
        }
        deliverResult(
            requestId: reqId,
            ok: true,
            payload: ["uri": uriString, "cancelled": false, "source": src],
            app: app
        )
    }

    func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
        picker.dismiss(animated: true)
        guard pendingCameraRequestId != 0, let app = pendingApp else { return }
        let reqId = pendingCameraRequestId
        let src = pendingCameraSource
        pendingCameraRequestId = 0
        pendingApp = nil
        deliverResult(
            requestId: reqId,
            ok: true,
            payload: ["uri": NSNull(), "cancelled": true, "source": src],
            app: app
        )
    }

    private func handleBiometrics(requestId: UInt64, method: String, args: [String: Any], app: OpaquePointer) {
        let context = LAContext()
        switch method {
        case "isAvailable":
            var err: NSError?
            let available = context.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &err)
            let btype: String = switch context.biometryType {
            case .faceID: "faceId"
            case .touchID: "touchId"
            default: available ? "biometric" : "none"
            }
            deliverResult(requestId: requestId, ok: true, payload: ["available": available, "biometryType": btype], app: app)
        case "authenticate":
            let reason = (args["reason"] as? String) ?? "Authenticate to continue"
            context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason) { success, error in
                DispatchQueue.main.async {
                    var payload: [String: Any] = ["authenticated": success]
                    payload["error"] = error?.localizedDescription ?? NSNull()
                    self.deliverResult(requestId: requestId, ok: true, payload: payload, app: app)
                }
            }
        default:
            deliverResult(requestId: requestId, ok: false, payload: ["error": "unknown biometrics method: \(method)"], app: app)
        }
    }

    private func handleNotifications(requestId: UInt64, method: String, args: [String: Any], app: OpaquePointer) {
        let center = UNUserNotificationCenter.current()
        switch method {
        case "schedule":
            let id = (args["id"] as? String) ?? "\(Int(Date().timeIntervalSince1970 * 1000))"
            let title = (args["title"] as? String) ?? "CraftUI"
            let body = (args["body"] as? String) ?? ""
            let delay = max(1.0, (args["delaySeconds"] as? NSNumber)?.doubleValue ?? 1.0)
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            content.sound = .default
            let trigger = UNTimeIntervalNotificationTrigger(timeInterval: delay, repeats: false)
            let req = UNNotificationRequest(identifier: id, content: content, trigger: trigger)
            center.add(req) { error in
                DispatchQueue.main.async {
                    if let error {
                        self.deliverResult(requestId: requestId, ok: false, payload: ["error": error.localizedDescription], app: app)
                    } else {
                        self.deliverResult(requestId: requestId, ok: true, payload: ["scheduled": true, "id": id], app: app)
                    }
                }
            }
        case "cancel":
            let id = (args["id"] as? String) ?? ""
            center.removePendingNotificationRequests(withIdentifiers: [id])
            center.removeDeliveredNotifications(withIdentifiers: [id])
            deliverResult(requestId: requestId, ok: true, payload: ["cancelled": true, "id": id], app: app)
        case "cancelAll":
            center.removeAllPendingNotificationRequests()
            center.removeAllDeliveredNotifications()
            deliverResult(requestId: requestId, ok: true, payload: ["cancelledAll": true], app: app)
        default:
            deliverResult(requestId: requestId, ok: false, payload: ["error": "unknown notifications method: \(method)"], app: app)
        }
    }

    private func handleUrlLauncher(requestId: UInt64, method: String, args: [String: Any], app: OpaquePointer) {
        let urlStr = (args["url"] as? String) ?? ""
        let lower = urlStr.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let allowed = lower.hasPrefix("https://") || lower.hasPrefix("http://") || lower.hasPrefix("mailto:") || lower.hasPrefix("tel:")
        guard let url = URL(string: urlStr), allowed else {
            let key = method == "canLaunch" ? "canLaunch" : "launched"
            deliverResult(requestId: requestId, ok: true, payload: [key: false, "url": urlStr], app: app)
            return
        }
        switch method {
        case "canLaunch":
            let ok = UIApplication.shared.canOpenURL(url)
            deliverResult(requestId: requestId, ok: true, payload: ["canLaunch": ok, "url": urlStr], app: app)
        case "launch":
            UIApplication.shared.open(url, options: [:]) { success in
                self.deliverResult(requestId: requestId, ok: true, payload: ["launched": success, "url": urlStr], app: app)
            }
        default:
            deliverResult(requestId: requestId, ok: false, payload: ["error": "unknown url_launcher method: \(method)"], app: app)
        }
    }

    private func handleMedia(requestId: UInt64, method: String, args: [String: Any], app: OpaquePointer) {
        let id = (args["id"] as? NSNumber)?.int64Value ?? 0
        switch method {
        case "openPlayer":
            let uriStr = (args["uri"] as? String) ?? ""
            let autoplay = (args["autoplay"] as? NSNumber)?.boolValue ?? false
            guard let url = URL(string: uriStr), !uriStr.isEmpty else {
                deliverResult(requestId: requestId, ok: false, payload: ["error": "invalid media uri"], app: app)
                return
            }
            let player = AVPlayer(url: url)
            mediaPlayers[id]?.pause()
            mediaPlayers[id] = player
            mediaMuted[id] = false
            mediaVolumes[id] = 1.0
            if autoplay {
                player.play()
            }
            deliverResult(requestId: requestId, ok: true, payload: ["opened": true, "id": id], app: app)
        case "setPlaying":
            let playing = (args["playing"] as? NSNumber)?.boolValue ?? false
            if playing {
                mediaPlayers[id]?.play()
            } else {
                mediaPlayers[id]?.pause()
            }
            deliverResult(requestId: requestId, ok: true, payload: ["playing": playing, "id": id], app: app)
        case "seek":
            let secs = max(0.0, (args["positionSecs"] as? NSNumber)?.doubleValue ?? 0.0)
            let target = CMTime(seconds: secs, preferredTimescale: 600)
            mediaPlayers[id]?.seek(to: target)
            deliverResult(requestId: requestId, ok: true, payload: ["positionSecs": secs, "id": id], app: app)
        case "setVolume":
            let vol = min(1.0, max(0.0, (args["volume"] as? NSNumber)?.floatValue ?? 1.0))
            mediaVolumes[id] = vol
            mediaPlayers[id]?.volume = (mediaMuted[id] ?? false) ? 0.0 : vol
            deliverResult(requestId: requestId, ok: true, payload: ["volume": Double(vol), "id": id], app: app)
        case "setMuted":
            let muted = (args["muted"] as? NSNumber)?.boolValue ?? false
            mediaMuted[id] = muted
            mediaPlayers[id]?.isMuted = muted
            deliverResult(requestId: requestId, ok: true, payload: ["muted": muted, "id": id], app: app)
        case "closePlayer":
            if let player = mediaPlayers.removeValue(forKey: id) {
                player.pause()
                player.replaceCurrentItem(with: nil)
            }
            mediaMuted.removeValue(forKey: id)
            mediaVolumes.removeValue(forKey: id)
            deliverResult(requestId: requestId, ok: true, payload: ["closed": true, "id": id], app: app)
        default:
            deliverResult(requestId: requestId, ok: false, payload: ["error": "unknown media method: \(method)"], app: app)
        }
    }
}
"#;

    let swift = r#"import Network
import QuartzCore
import UIKit
import UniformTypeIdentifiers
import WebKit

final class CraftUIAccessibilityElement: UIAccessibilityElement {
    let craftNodeId: UInt64
    weak var hostApp: AnyObject?
    var appPtr: OpaquePointer?

    init(accessibilityContainer container: Any, nodeId: UInt64, app: OpaquePointer?) {
        self.craftNodeId = nodeId
        self.appPtr = app
        super.init(accessibilityContainer: container)
    }

    override func accessibilityActivate() -> Bool {
        guard let app = appPtr else { return false }
        return craftui_ios_app_a11y_activate(app, craftNodeId)
    }

    override func accessibilityElementDidBecomeFocused() {
        if let app = appPtr {
            _ = craftui_ios_app_a11y_focus(app, craftNodeId)
        }
    }
}

final class CraftUIMetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    var craftApp: OpaquePointer?
    private var cachedA11yElements: [Any]?

    override var isAccessibilityElement: Bool {
        get { false }
        set {}
    }

    func invalidateA11yCache() {
        cachedA11yElements = nil
        UIAccessibility.post(notification: .layoutChanged, argument: nil)
    }

    override var accessibilityElements: [Any]? {
        get {
            if let cached = cachedA11yElements { return cached }
            guard let app = craftApp else { return nil }
            var buf = [UInt8](repeating: 0, count: 4096)
            var n = buf.withUnsafeMutableBufferPointer { ptr in
                craftui_ios_app_a11y_snapshot_json(app, ptr.baseAddress, ptr.count)
            }
            if n < 0 {
                buf = [UInt8](repeating: 0, count: Int(-n) + 1)
                n = buf.withUnsafeMutableBufferPointer { ptr in
                    craftui_ios_app_a11y_snapshot_json(app, ptr.baseAddress, ptr.count)
                }
            }
            guard n > 0,
                  let arr = try? JSONSerialization.jsonObject(with: Data(buf.prefix(Int(n)))) as? [[String: Any]] else {
                return nil
            }
            var els: [UIAccessibilityElement] = []
            for item in arr {
                let role = (item["role"] as? String) ?? "container"
                let label = item["label"] as? String
                let value = item["value"] as? String
                if label == nil && value == nil && role == "container" { continue }
                let nid = (item["id"] as? NSNumber)?.uint64Value ?? 0
                let el = CraftUIAccessibilityElement(accessibilityContainer: self, nodeId: nid, app: app)
                el.accessibilityLabel = label
                el.accessibilityValue = value
                let x = (item["x"] as? NSNumber)?.doubleValue ?? 0
                let y = (item["y"] as? NSNumber)?.doubleValue ?? 0
                let w = (item["width"] as? NSNumber)?.doubleValue ?? 0
                let h = (item["height"] as? NSNumber)?.doubleValue ?? 0
                el.accessibilityFrameInContainerSpace = CGRect(x: x, y: y, width: w, height: h)
                var traits: UIAccessibilityTraits = []
                if role == "button" { traits.insert(.button) }
                if role == "text" { traits.insert(.staticText) }
                if role == "slider" { traits.insert(.adjustable) }
                if let flags = item["flags"] as? [String: Any], (flags["disabled"] as? Bool) == true {
                    traits.insert(.notEnabled)
                }
                el.accessibilityTraits = traits
                els.append(el)
            }
            cachedA11yElements = els
            return els
        }
        set { cachedA11yElements = newValue }
    }
}

final class CraftUIViewController: UIViewController, UIKeyInput, UIDocumentPickerDelegate, WKScriptMessageHandler {
    private let metalView = CraftUIMetalView()
    private let permissionBroker = CraftUIPermissionBroker()
    private let methodChannelRouter = CraftUIMethodChannelRouter()
    private let pathMonitor = NWPathMonitor()
    private var app: OpaquePointer?
    private var displayLink: CADisplayLink?
    private var lastTimestamp: CFTimeInterval = 0
    private var keyboardActive = false
    private var pendingFileDialogRequestId: UInt64 = 0
    private var overlayWebView: WKWebView?

    var hasText: Bool { true }
    override var canBecomeFirstResponder: Bool { true }

    override func loadView() {
        metalView.isMultipleTouchEnabled = true
        metalView.metalLayer.pixelFormat = .bgra8Unorm
        view = metalView
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        let scale = Float(UIScreen.main.nativeScale)
        let layerDesc = IosMetalLayerDescriptor(
            ca_metal_layer: Unmanaged.passUnretained(metalView.metalLayer).toOpaque(),
            width_pt: Float(view.bounds.width),
            height_pt: Float(view.bounds.height),
            contents_scale: scale
        )
        app = craftui_ios_app_launch(layerDesc, nil, nil)
        metalView.craftApp = app
        if let app, let errPtr = craftui_ios_app_last_error(app) {
            NSLog("CraftUI launch error: %@", String(cString: errPtr))
            craftui_ios_app_clear_error(app)
        }
        if let app {
            for (k, v) in permissionBroker.loadAllKeychainSecrets() {
                var kb = Array(k.utf8)
                var vb = Array(v.utf8)
                kb.withUnsafeMutableBufferPointer { kp in
                    vb.withUnsafeMutableBufferPointer { vp in
                        craftui_ios_app_hydrate_secret(app, kp.baseAddress, kp.count, vp.baseAddress, vp.count)
                    }
                }
            }
        }

        UIDevice.current.isBatteryMonitoringEnabled = true
        pushBatteryTelemetry()

        pathMonitor.pathUpdateHandler = { [weak self] path in
            DispatchQueue.main.async {
                guard let self, let app = self.app else { return }
                let code: UInt8 = if path.status != .satisfied {
                    1
                } else if path.usesInterfaceType(.wifi) {
                    2
                } else if path.usesInterfaceType(.cellular) {
                    3
                } else if path.usesInterfaceType(.wiredEthernet) {
                    4
                } else {
                    0
                }
                craftui_ios_app_set_network_status(app, code)
            }
        }
        pathMonitor.start(queue: DispatchQueue.global(qos: .utility))

        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleKeyboard(_:)),
            name: UIResponder.keyboardWillChangeFrameNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleBattery(_:)),
            name: UIDevice.batteryLevelDidChangeNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleDidBecomeActive),
            name: UIApplication.didBecomeActiveNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleDidEnterBackground),
            name: UIApplication.didEnterBackgroundNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(handleMemoryWarning),
            name: UIApplication.didReceiveMemoryWarningNotification,
            object: nil
        )

        let link = CADisplayLink(target: self, selector: #selector(stepFrame(_:)))
        link.add(to: .main, forMode: .common)
        displayLink = link
    }

    override func viewDidLayoutSubviews() {
        super.viewDidLayoutSubviews()
        guard let app else { return }
        let scale = Float(view.window?.screen.nativeScale ?? UIScreen.main.nativeScale)
        metalView.metalLayer.contentsScale = CGFloat(scale)
        craftui_ios_app_resize(app, Float(view.bounds.width), Float(view.bounds.height), scale)
        let sa = view.safeAreaInsets
        craftui_ios_app_set_safe_area(app, Float(sa.top), Float(sa.right), Float(sa.bottom), Float(sa.left))
    }

    @objc private func handleKeyboard(_ note: Notification) {
        guard let app,
              let endFrame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        let overlap = max(0, view.bounds.maxY - view.convert(endFrame, from: nil).minY)
        craftui_ios_app_set_keyboard(app, Float(overlap), overlap > 0)
    }

    @objc private func handleBattery(_ note: Notification) { pushBatteryTelemetry() }
    @objc private func handleDidBecomeActive() { if let app { craftui_ios_app_push_lifecycle(app, 0) } }
    @objc private func handleDidEnterBackground() { if let app { craftui_ios_app_push_lifecycle(app, 1) } }
    @objc private func handleMemoryWarning() { if let app { craftui_ios_app_push_lifecycle(app, 4) } }

    private func pushBatteryTelemetry() {
        guard let app else { return }
        let level = UIDevice.current.batteryLevel
        let pct: Int16 = level < 0 ? -1 : Int16((level * 100.0).rounded())
        let charging = UIDevice.current.batteryState == .charging || UIDevice.current.batteryState == .full
        craftui_ios_app_set_battery(app, pct, charging)
    }

    @objc private func stepFrame(_ link: CADisplayLink) {
        guard let app else { return }
        let dt = lastTimestamp == 0 ? 0.016 : Float(min(0.05, max(0.001, link.timestamp - lastTimestamp)))
        lastTimestamp = link.timestamp
        let flags = craftui_ios_app_tick(app, dt)
        let wantsKeyboard = (flags & 0b010) != 0
        if wantsKeyboard && !keyboardActive {
            keyboardActive = true
            becomeFirstResponder()
        } else if !wantsKeyboard && keyboardActive {
            keyboardActive = false
            resignFirstResponder()
        }
        if (flags & 0b100) != 0, let errPtr = craftui_ios_app_last_error(app) {
            NSLog("CraftUI runtime error: %@", String(cString: errPtr))
            craftui_ios_app_clear_error(app)
        }
        drainPlatformCommands(app)
        let animating = (flags & 0b001) != 0
        if !craftui_ios_app_needs_display_link(app, animating) {
            link.isPaused = true
        }
    }

    private func wakeDisplayLink() {
        displayLink?.isPaused = false
    }

    private func drainPlatformCommands(_ app: OpaquePointer) {
        var buffer = [UInt8](repeating: 0, count: 4096)
        while true {
            let n = buffer.withUnsafeMutableBufferPointer { ptr in
                craftui_ios_app_poll_command_json(app, ptr.baseAddress, ptr.count)
            }
            if n == 0 {
                break
            }
            if n < 0 {
                buffer = [UInt8](repeating: 0, count: Int(-n) + 1)
                continue
            }
            let data = Data(buffer.prefix(Int(n)))
            guard let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let type = json["type"] as? String else {
                continue
            }
            handleCommand(type: type, json: json, app: app)
        }
    }

    private func handleCommand(type: String, json: [String: Any], app: OpaquePointer) {
        switch type {
        case "request_permission":
            if let key = json["key"] as? String {
                let reqId = (json["request_id"] as? NSNumber)?.uint64Value ?? 0
                permissionBroker.requestPermission(requestId: reqId, key: key, app: app)
            }
        case "open_app_settings":
            if let url = URL(string: UIApplication.openSettingsURLString) {
                UIApplication.shared.open(url)
            }
        case "haptic":
            switch json["style"] as? String {
            case "selection":
                UISelectionFeedbackGenerator().selectionChanged()
            case "success":
                UINotificationFeedbackGenerator().notificationOccurred(.success)
            case "warning":
                UINotificationFeedbackGenerator().notificationOccurred(.warning)
            case "error":
                UINotificationFeedbackGenerator().notificationOccurred(.error)
            case "heavy":
                UIImpactFeedbackGenerator(style: .heavy).impactOccurred()
            case "medium":
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
            default:
                UIImpactFeedbackGenerator(style: .light).impactOccurred()
            }
        case "share":
            var items: [Any] = []
            if let txt = json["text"] as? String { items.append(txt) }
            if let urlStr = json["url"] as? String, let url = URL(string: urlStr) { items.append(url) }
            if !items.isEmpty {
                let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
                present(sheet, animated: true)
            }
        case "sync_secret":
            if let k = json["key"] as? String, let v = json["value"] as? String {
                permissionBroker.saveKeychainSecret(key: k, value: v)
            }
        case "delete_secret":
            if let k = json["key"] as? String {
                permissionBroker.deleteKeychainSecret(key: k)
            }
        case "open_file_dialog":
            let reqId = (json["request_id"] as? NSNumber)?.uint64Value ?? 0
            let multiple = (json["multiple"] as? Bool) ?? false
            let directory = (json["directory"] as? Bool) ?? false
            let exts = (json["extensions"] as? [String]) ?? []
            var types: [UTType] = []
            if directory {
                types = [.folder]
            } else {
                for ext in exts {
                    if let t = UTType(filenameExtension: ext) {
                        types.append(t)
                    }
                }
                if types.isEmpty { types = [.item] }
            }
            pendingFileDialogRequestId = reqId
            let picker = UIDocumentPickerViewController(forOpeningContentTypes: types, asCopy: !directory)
            picker.allowsMultipleSelection = multiple
            picker.delegate = self
            present(picker, animated: true)
        case "save_file_dialog":
            let reqId = (json["request_id"] as? NSNumber)?.uint64Value ?? 0
            let name = (json["default_name"] as? String) ?? "document"
            let tempUrl = FileManager.default.temporaryDirectory.appendingPathComponent(name)
            if !FileManager.default.fileExists(atPath: tempUrl.path) {
                FileManager.default.createFile(atPath: tempUrl.path, contents: Data())
            }
            pendingFileDialogRequestId = reqId
            let picker = UIDocumentPickerViewController(forExporting: [tempUrl], asCopy: true)
            picker.delegate = self
            present(picker, animated: true)
        case "method_channel":
            let reqId = (json["request_id"] as? NSNumber)?.uint64Value ?? 0
            let channel = (json["channel"] as? String) ?? ""
            let method = (json["method"] as? String) ?? ""
            let parsedArgs: [String: Any]
            if let argsDict = json["args"] as? [String: Any] {
                parsedArgs = argsDict
            } else {
                let argsJson = (json["args_json"] as? String) ?? "{}"
                parsedArgs = (argsJson.data(using: .utf8)
                    .flatMap { try? JSONSerialization.jsonObject(with: $0) } as? [String: Any]) ?? [:]
            }
            methodChannelRouter.dispatch(
                requestId: reqId,
                channel: channel,
                method: method,
                args: parsedArgs,
                presenter: self,
                app: app
            )
        default:
            break
        }
    }

    private func sendTouches(_ touches: Set<UITouch>, phase: UInt8) {
        guard let app else { return }
        for t in touches {
            let pt = t.location(in: view)
            let tid = UInt64(bitPattern: Int64(ObjectIdentifier(t).hashValue))
            _ = craftui_ios_app_touch(app, tid, phase, Float(pt.x), Float(pt.y), UInt64(t.timestamp * 1000.0))
        }
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        wakeDisplayLink()
        sendTouches(touches, phase: 0)
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { sendTouches(touches, phase: 1) }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) { sendTouches(touches, phase: 2) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { sendTouches(touches, phase: 3) }

    func setMarkedText(_ markedText: String?, selectedRange: NSRange) {
        guard let app else { return }
        wakeDisplayLink()
        let text = markedText ?? ""
        var bytes = Array(text.utf8)
        let cursorEnd = max(0, min(bytes.count, selectedRange.location + selectedRange.length))
        bytes.withUnsafeMutableBufferPointer { buf in
            _ = craftui_ios_app_set_marked_text(app, buf.baseAddress, buf.count, cursorEnd)
        }
    }

    func unmarkText() {
        guard let app else { return }
        wakeDisplayLink()
        var empty: [UInt8] = []
        empty.withUnsafeMutableBufferPointer { buf in
            _ = craftui_ios_app_set_marked_text(app, buf.baseAddress, 0, 0)
        }
    }

    func insertText(_ text: String) {
        guard let app else { return }
        wakeDisplayLink()
        var bytes = Array(text.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            _ = craftui_ios_app_insert_text(app, buf.baseAddress, buf.count)
        }
    }

    func deleteBackward() {
        guard let app else { return }
        _ = craftui_ios_app_delete_backward(app)
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        guard let app else { return }
        let reqId = pendingFileDialogRequestId
        pendingFileDialogRequestId = 0
        let paths = urls.map { $0.path }
        let json = (try? JSONSerialization.data(withJSONObject: paths, options: []))
            .flatMap { String(data: $0, encoding: .utf8) } ?? "[]"
        var bytes = Array(json.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            craftui_ios_app_deliver_file_dialog_result(app, reqId, buf.baseAddress, buf.count)
        }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        guard let app else { return }
        let reqId = pendingFileDialogRequestId
        pendingFileDialogRequestId = 0
        let empty = Array("[]".utf8)
        empty.withUnsafeBufferPointer { buf in
            craftui_ios_app_deliver_file_dialog_result(app, reqId, buf.baseAddress, buf.count)
        }
    }

    func showOverlayWebView(url: String?, html: String?, frame: CGRect, ipcScript: String?) {
        let wv: WKWebView
        if let existing = overlayWebView {
            wv = existing
        } else {
            let content = WKUserContentController()
            content.add(self, name: "craftui")
            if let ipcScript, !ipcScript.isEmpty {
                let userScript = WKUserScript(source: ipcScript, injectionTime: .atDocumentStart, forMainFrameOnly: true)
                content.addUserScript(userScript)
            }
            let cfg = WKWebViewConfiguration()
            cfg.userContentController = content
            wv = WKWebView(frame: frame, configuration: cfg)
            view.addSubview(wv)
            overlayWebView = wv
        }
        wv.frame = frame
        wv.isHidden = false
        if let url, let parsed = URL(string: url) {
            wv.load(URLRequest(url: parsed))
        } else if let html {
            wv.loadHTMLString(html, baseURL: URL(string: "https://craftui.local/"))
        }
    }

    func hideOverlayWebView() {
        overlayWebView?.isHidden = true
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.name == "craftui", let app else { return }
        let payload = (message.body as? String) ?? "{}"
        var bytes = Array(payload.utf8)
        bytes.withUnsafeMutableBufferPointer { buf in
            craftui_ios_app_deliver_method_channel_result(app, 0, true, buf.baseAddress, buf.count)
        }
    }

    deinit {
        pathMonitor.cancel()
        displayLink?.invalidate()
        NotificationCenter.default.removeObserver(self)
        if let app { craftui_ios_app_destroy(app) }
    }
}
"#;

    let mut extra_plist = String::new();
    for (key, desc) in effective_manifest.ios_info_plist_usage_entries() {
        use std::fmt::Write as _;
        let _ = writeln!(
            extra_plist,
            "  <key>{}</key>\n  <string>{}</string>",
            xml_escape(&key),
            xml_escape(&desc)
        );
    }
    let bg_modes = effective_manifest.ios_background_modes();
    if !bg_modes.is_empty() {
        use std::fmt::Write as _;
        let _ = writeln!(extra_plist, "  <key>UIBackgroundModes</key>\n  <array>");
        for m in bg_modes {
            let _ = writeln!(extra_plist, "    <string>{}</string>", xml_escape(&m));
        }
        let _ = writeln!(extra_plist, "  </array>");
    }

    let info_plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>{}</string>
  <key>CFBundleIdentifier</key>
  <string>{}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>{}</string>
  <key>MinimumOSVersion</key>
  <string>{}</string>
  <key>UIRequiredDeviceCapabilities</key>
  <array><string>arm64</string><string>metal</string></array>
{}</dict>
</plist>
"#,
        xml_escape(&effective_manifest.app.name),
        xml_escape(&effective_manifest.app.id),
        xml_escape(&effective_manifest.app.version),
        xml_escape(&effective_manifest.ios.deployment_target),
        extra_plist
    );

    let app_delegate = r#"import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        configurationForConnecting connectingSceneSession: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        return UISceneConfiguration(name: "Default Configuration", sessionRole: connectingSceneSession.role)
    }
}
"#;

    let scene_delegate = r#"import UIKit

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(
        _ scene: UIScene,
        willConnectTo session: UISceneSession,
        options connectionOptions: UIScene.ConnectionOptions
    ) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let win = UIWindow(windowScene: windowScene)
        win.rootViewController = CraftUIViewController()
        win.makeKeyAndVisible()
        self.window = win
    }
}
"#;

    let project_yml = format!(
        r#"name: {name}
options:
  bundleIdPrefix: {bundle_id}
targets:
  {name}:
    type: application
    platform: iOS
    deploymentTarget: "{deploy}"
    sources:
      - path: .
        excludes:
          - "*.md"
          - "project.yml"
    settings:
      base:
        INFOPLIST_FILE: Info.plist
        SWIFT_OBJC_BRIDGING_HEADER: CraftUI.h
        OTHER_LDFLAGS:
          - "-l{lib}"
          - "-framework Metal"
          - "-framework QuartzCore"
          - "-framework UIKit"
          - "-framework Network"
          - "-framework AVFoundation"
          - "-framework UniformTypeIdentifiers"
          - "-framework WebKit"
"#,
        name = effective_manifest.app.name.replace(' ', ""),
        bundle_id = effective_manifest.app.id,
        deploy = effective_manifest.ios.deployment_target,
        lib = rust_lib_name,
    );

    let readme = format!(
        "# {} (iOS UIKit + Metal + VoiceOver + Native Permissions Bridge)\n\n1. On macOS with Xcode installed, build the static library:\n   ```sh\n   cargo build --target aarch64-apple-ios --release -p {rust_lib_name}\n   # or simulator:\n   cargo build --target aarch64-apple-ios-sim -p {rust_lib_name}\n   ```\n2. Generate the Xcode project with XcodeGen (`xcodegen generate` using `project.yml`) or add `AppDelegate.swift`, `SceneDelegate.swift`, `CraftUI.h`, `CraftUIPermissions.swift`, `CraftUIViewController.swift`, and `Info.plist` manually.\n",
        effective_manifest.app.name
    );

    std::fs::write(out_dir.join("CraftUI.h"), header)
        .and_then(|_| std::fs::write(out_dir.join("CraftUIPermissions.swift"), permissions_swift))
        .and_then(|_| std::fs::write(out_dir.join("CraftUIViewController.swift"), swift))
        .and_then(|_| std::fs::write(out_dir.join("AppDelegate.swift"), app_delegate))
        .and_then(|_| std::fs::write(out_dir.join("SceneDelegate.swift"), scene_delegate))
        .and_then(|_| std::fs::write(out_dir.join("project.yml"), project_yml))
        .and_then(|_| std::fs::write(out_dir.join("Info.plist"), info_plist))
        .and_then(|_| std::fs::write(out_dir.join("README.md"), readme))
        .map_err(|e| CraftError::Platform(format!("failed writing ios template: {e}")))?;
    Ok(())
}
