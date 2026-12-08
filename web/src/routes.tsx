import { Navigate, Route, Routes } from "react-router"
import App from "./App"

function RouteMarker() {
  return null
}

export function AppRoutes() {
  return (
    <Routes>
      <Route element={<App />}>
        <Route index element={<RouteMarker />} />
        <Route path="scans/:scanId" element={<RouteMarker />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  )
}
